use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::fonts::FontZone;
use crate::look_format::{self, FormatReport};
use crate::storage::store::{NativeStore, StoreError};
use crate::theme::{to_hex, validate_personal_document, GradientGeometry, ThemeDefinition};

const MAX_THEME_BYTES: u64 = 2 * 1024 * 1024;

pub(crate) fn suggested_file_name(name: &str) -> String {
    let mut stem = name
        .trim()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    while stem.contains("--") {
        stem = stem.replace("--", "-");
    }
    stem = stem.trim_matches(['-', '_']).to_owned();
    if stem.is_empty() {
        stem = "custom-theme".into();
    }
    if is_windows_device(&stem) {
        stem.push_str("-theme");
    }
    stem.truncate(80);
    format!("{stem}.json")
}

/// Windows opens a device instead of a file for these names, whatever the
/// extension: a theme called "Nul" would be written nowhere.
fn is_windows_device(stem: &str) -> bool {
    matches!(stem, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|port| {
            stem.strip_prefix(port)
                .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']))
        })
}

pub(crate) fn unique_file_name(directory: &Path, name: &str) -> String {
    let base = suggested_file_name(name);
    let stem = base
        .strip_suffix(".json")
        .unwrap_or("custom-theme")
        .to_owned();
    let mut candidate = base;
    let mut suffix = 2_u32;
    while directory.join(&candidate).exists() {
        candidate = format!("{stem}-{suffix}.json");
        suffix = suffix.saturating_add(1);
    }
    candidate
}

pub(crate) fn read_theme_file(path: &Path) -> Result<Value, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_THEME_BYTES {
        return Err("theme file exceeds 2 MiB".into());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_THEME_BYTES {
        return Err("theme file exceeds 2 MiB".into());
    }
    let document: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    // Older formats are brought up to date; newer ones are refused.
    let (document, _) =
        look_format::upgrade_theme_document(document).map_err(|error| error.to_string())?;
    validate_personal_document(&document)?;
    Ok(document)
}

pub(crate) fn encoded_theme(document: &mut Value) -> Result<Vec<u8>, String> {
    validate_personal_document(document)?;
    // Files always say their format, even when the source left it out.
    if let Some(object) = document.as_object_mut() {
        if object.get("version").is_none_or(Value::is_null) {
            object.insert("version".into(), look_format::THEME_FORMAT_VERSION.into());
        }
    }
    update_metadata_times(document);
    let bytes = serde_json::to_vec_pretty(document).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_THEME_BYTES {
        return Err("theme file exceeds 2 MiB".into());
    }
    Ok(bytes)
}

/// Imports a theme file and also returns what the check found: errors
/// refuse the import, warnings (things the app ignores) are logged and
/// returned so the caller can show them.
pub(crate) fn import_theme_file(
    store: &NativeStore,
    source: &Path,
) -> Result<(String, Value, FormatReport), String> {
    let mut document = read_theme_file(source)?;
    clear_edit_mark(&mut document);
    let report = look_format::validate_theme_document(&document);
    if !report.warnings.is_empty() {
        tracing::warn!(
            "imported theme {}: {}",
            source.display(),
            report.summary(10)
        );
    }
    let name = document["metadata"]["name"]
        .as_str()
        .ok_or_else(|| "theme name is missing".to_owned())?
        .to_owned();
    let themes_dir = store.profile_dir().join("themes");
    let file_name = unique_file_name(&themes_dir, &name);
    let saved_file_name = save_theme_document(store, &file_name, &name, &mut document)?;
    Ok((saved_file_name, document, report))
}

/// Sets a theme document's `metadata.id` to its file's stem. The file name is
/// the one owner of a personal theme's identity (`personal:<profile>:<stem>`);
/// a copy that kept its source's id said it was the source.
pub(crate) fn set_file_identity(document: &mut Value, file_name: &str) {
    let Some(object) = document.as_object_mut() else {
        return;
    };
    let metadata = object.entry("metadata").or_insert_with(|| json!({}));
    if let Some(metadata) = metadata.as_object_mut() {
        metadata.insert(
            "id".into(),
            Value::String(file_name.trim_end_matches(".json").to_owned()),
        );
    }
}

/// Added to the name of a file that only keeps unsaved edits.
const EDIT_SUFFIX: &str = " (edited)";

/// The theme these unsaved edits were made to (empty: none), or `None` for
/// an ordinary theme document.
pub(crate) fn edit_of(document: &Value) -> Option<&str> {
    document["metadata"]["editOf"].as_str()
}

/// Turns `document` into kept edits of `origin`: marked, and named after it.
/// Older versions ignore the mark and list the file as a theme.
pub(crate) fn mark_edit(document: &mut Value, origin: &str) {
    let name = theme_name_without_edit(document);
    document["metadata"]["editOf"] = json!(origin);
    document["metadata"]["name"] = json!(format!("{name}{EDIT_SUFFIX}"));
}

/// Turns kept edits back into an ordinary theme document.
pub(crate) fn clear_edit_mark(document: &mut Value) {
    if edit_of(document).is_none() {
        return;
    }
    let name = theme_name_without_edit(document);
    document["metadata"]["name"] = json!(name);
    if let Some(metadata) = document["metadata"].as_object_mut() {
        metadata.remove("editOf");
    }
}

/// The document's name; for kept edits, that of the theme they belong to.
pub(crate) fn theme_name_without_edit(document: &Value) -> String {
    let name = document["metadata"]["name"]
        .as_str()
        .unwrap_or("Custom theme");
    match edit_of(document) {
        Some(_) => name.strip_suffix(EDIT_SUFFIX).unwrap_or(name),
        None => name,
    }
    .to_owned()
}

/// Saves `document` as a new theme file, under the next free name if
/// `requested_file_name` is taken meanwhile. Its `metadata.id` always
/// matches the file it ends up in. Returns the file name used.
pub(crate) fn save_theme_document(
    store: &NativeStore,
    requested_file_name: &str,
    theme_name: &str,
    document: &mut Value,
) -> Result<String, String> {
    let directory = store.profile_dir().join("themes");
    let mut file_name = requested_file_name.to_owned();
    for _ in 0..32 {
        set_file_identity(document, &file_name);
        let bytes = encoded_theme(document)?;
        match store.write_theme_file(&file_name, &bytes, false) {
            Ok(()) => return Ok(file_name),
            Err(StoreError::ThemeCollision) => {
                file_name = unique_file_name(&directory, theme_name);
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("theme filename kept colliding; choose another name and retry".into())
}

/// Overwrites a theme file only when it still holds the bytes this window last loaded.
pub(crate) fn replace_theme_file(
    store: &NativeStore,
    file_name: &str,
    bytes: &[u8],
    expected: Option<[u8; 32]>,
) -> Result<String, String> {
    let result = match expected {
        Some(digest) => store.replace_theme_file_if_unchanged(file_name, bytes, digest),
        None => store.write_theme_file(file_name, bytes, true),
    };
    result
        .map(|()| file_name.to_owned())
        .map_err(|error| error.to_string())
}

pub(crate) fn export_theme_file(
    destination: &Path,
    document: &mut Value,
) -> Result<PathBuf, String> {
    let mut destination = destination.to_path_buf();
    if destination.extension().is_none() {
        destination.set_extension("json");
    }
    if !destination
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return Err("theme export path must end in .json".into());
    }
    let bytes = encoded_theme(document)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "export file already exists; choose another name".to_owned()
            } else {
                error.to_string()
            }
        })?;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&destination);
        return Err(error.to_string());
    }
    Ok(destination)
}

pub(crate) fn document_from_theme(theme: &ThemeDefinition, name: &str) -> Value {
    let name = if name.trim().is_empty() {
        format!("{} Copy", theme.name)
    } else {
        name.trim().to_owned()
    };
    let timestamp = now_rfc3339();
    let terminal = &theme.terminal_colors;
    let geometry = theme.effects.gradient_geometry;
    let (gradient_type, gradient_angle, radial_position) = match geometry {
        GradientGeometry::Linear { angle_degrees } => ("linear", angle_degrees, "center"),
        GradientGeometry::RepeatingLinear { angle_degrees } => {
            ("repeating-linear", angle_degrees, "center")
        }
        GradientGeometry::Radial { center } => ("radial", 135.0, center_name(center)),
        GradientGeometry::RepeatingRadial { center } => {
            ("repeating-radial", 135.0, center_name(center))
        }
        GradientGeometry::Conic {
            center,
            angle_degrees,
        } => ("conic", angle_degrees, center_name(center)),
        GradientGeometry::RepeatingConic {
            center,
            angle_degrees,
        } => ("repeating-conic", angle_degrees, center_name(center)),
    };
    let gradient_colors = theme
        .effects
        .gradient
        .map(|colors| colors.map(to_hex).to_vec())
        .unwrap_or_default();
    let typography = theme.typography.clone().unwrap_or_default();
    let mut document = json!({
        "version": 1,
        "metadata": {
            "nativeThemeVersion": theme.native_version.unwrap_or(1),
            "id": suggested_file_name(&name).trim_end_matches(".json"),
            "name": name,
            "description": theme.description,
            "createdAt": timestamp,
            "updatedAt": timestamp,
        },
        "theme": {
            "mode": "dark",
            "app": {
                "shell": {
                    "background": to_hex(theme.colors.canvas),
                    "backgroundSecondary": to_hex(theme.colors.panel),
                    "buttonBackground": to_hex(theme.colors.raised),
                    "textMain": to_hex(theme.colors.text),
                    "textDim": to_hex(theme.colors.muted),
                    "accent": to_hex(theme.colors.accent),
                    "accentHover": to_hex(theme.colors.accent_hover),
                    "border": to_hex(theme.colors.border),
                    "paneDivider": {
                        "color": to_hex(theme.pane_divider.color),
                        "thickness": theme.pane_divider.thickness,
                    },
                },
                "tabs": {
                    "background": to_hex(theme.colors.tabs_background),
                    "idleBackground": to_hex(theme.colors.tabs_idle),
                    "activeBackground": to_hex(theme.colors.tabs_active),
                    "activeBorder": to_hex(theme.colors.tabs_border),
                },
                "presetDock": {
                    "background": to_hex(theme.colors.dock_background),
                    "accent": to_hex(theme.colors.accent_alt),
                    "buttonBackground": to_hex(theme.colors.dock_button),
                    "buttonHover": to_hex(theme.colors.dock_button_hover),
                    "buttonText": to_hex(theme.colors.dock_button_text),
                },
                "settings": { "background": to_hex(theme.colors.settings_background) },
                "statusBar": {
                    "background": to_hex(theme.colors.status_background),
                    "text": to_hex(theme.colors.status_text),
                    "border": to_hex(theme.colors.status_border),
                    "warning": to_hex(theme.colors.warning),
                },
            },
            "terminal": {
                "background": terminal.background,
                "foreground": terminal.foreground,
                "ansiColors": {
                    "black": terminal.black,
                    "red": terminal.red,
                    "green": terminal.green,
                    "yellow": terminal.yellow,
                    "blue": terminal.blue,
                    "magenta": terminal.magenta,
                    "cyan": terminal.cyan,
                    "white": terminal.white,
                    "brightBlack": terminal.bright_black,
                    "brightRed": terminal.bright_red,
                    "brightGreen": terminal.bright_green,
                    "brightYellow": terminal.bright_yellow,
                    "brightBlue": terminal.bright_blue,
                    "brightMagenta": terminal.bright_magenta,
                    "brightCyan": terminal.bright_cyan,
                    "brightWhite": terminal.bright_white,
                },
                "useGradient": theme.effects.gradient.is_some(),
                "gradientColors": gradient_colors,
                "gradientType": gradient_type,
                "gradientAngle": gradient_angle,
                "gradientRadialPosition": radial_position,
                "gradientAnimation": theme.effects.gradient_animation,
                "fontFamily": typography.terminal.family,
                "fontSize": typography.terminal.size,
                "fontWeight": typography.terminal.weight,
                "letterSpacing": typography.terminal.letter_spacing,
                "fontWeightBold": typography.terminal_bold_weight,
                "drawBoldTextInBrightColors": typography.draw_bold_bright,
            },
            "typography": {
                "shell": font_zone(&typography.shell),
                "tabs": font_zone(&typography.tabs),
                "presetDock": font_zone(&typography.preset_dock),
                "settings": font_zone(&typography.settings),
                "assistant": font_zone(&typography.assistant),
                "statusBar": font_zone(&typography.status_bar),
                "terminal": font_zone(&typography.terminal),
            },
        },
        "effects": {
            "shaderBackground": theme.effects.shader_background,
            "masterDisabled": theme.effects.master_disabled,
            "staticEnabled": theme.effects.static_opacity > 0.0,
            "staticOpacity": theme.effects.static_opacity,
            "staticDensity": theme.effects.static_density,
            "staticIntensity": theme.effects.static_intensity * 100.0,
            "staticAmplitude": theme.effects.static_amplitude * 100.0,
            "staticBrightness": theme.effects.static_brightness * 100.0,
            "scanlinesEnabled": theme.effects.scanlines_strength > 0.0,
            "scanlinesStrength": theme.effects.scanlines_strength,
            "scanlinesPeriod": theme.effects.scanlines_period,
            "rowBandingEnabled": theme.effects.row_banding_enabled,
            "rowBandingColor": to_hex(theme.effects.row_banding_color),
            "rowBandingOpacity": theme.effects.row_banding_opacity * 100.0,
            "simpleNoiseEnabled": theme.effects.simple_noise_enabled,
            "simpleNoiseAmount": theme.effects.simple_noise_amount * 100.0,
            "simpleNoiseResolution": theme.effects.simple_noise_resolution * 100.0,
            "simpleNoiseFps": theme.effects.simple_noise_fps,
            "simpleNoiseMinBrightness": theme.effects.simple_noise_min_brightness * 100.0,
            "simpleNoiseMaxBrightness": theme.effects.simple_noise_max_brightness * 100.0,
            "simpleNoiseIdleEnabled": theme.effects.simple_noise_idle_enabled,
            "simpleNoiseIdleAmount": theme.effects.simple_noise_idle_amount * 100.0,
            "simpleNoiseIdleDelaySeconds": theme.effects.simple_noise_idle_delay_seconds,
            "simpleNoiseIdleRampSeconds": theme.effects.simple_noise_idle_ramp_seconds,
        },
    });
    if let Some(backing) = &theme.text_backing {
        document["theme"]["terminal"]["textBacking"] = backing.to_value();
    }
    document
}

/// Writes a terminal font into a theme document, where `document_from_theme`
/// puts it (the terminal keys win over `typography.terminal` when parsed).
pub(crate) fn set_document_terminal_font(document: &mut Value, font: &crate::fonts::PaneFont) {
    let terminal = &mut document["theme"]["terminal"];
    terminal["fontFamily"] = json!(font.zone.family);
    terminal["fontSize"] = json!(font.zone.size);
    terminal["fontWeight"] = json!(font.zone.weight);
    terminal["letterSpacing"] = json!(font.zone.letter_spacing);
    terminal["fontWeightBold"] = json!(font.bold_weight);
    terminal["drawBoldTextInBrightColors"] = json!(font.draw_bold_bright);
    if document["theme"]["typography"].is_object() {
        document["theme"]["typography"]["terminal"] = font_zone(&font.zone);
    }
}

/// Writes every font zone into a theme document.
pub(crate) fn set_document_typography(document: &mut Value, typography: &crate::fonts::Typography) {
    set_document_terminal_font(document, &crate::fonts::PaneFont::from(typography));
    let zones = &mut document["theme"]["typography"];
    for (key, zone) in [
        ("shell", &typography.shell),
        ("tabs", &typography.tabs),
        ("presetDock", &typography.preset_dock),
        ("settings", &typography.settings),
        ("assistant", &typography.assistant),
        ("statusBar", &typography.status_bar),
        ("terminal", &typography.terminal),
    ] {
        zones[key] = font_zone(zone);
    }
}

fn font_zone(zone: &FontZone) -> Value {
    json!({
        "fontFamily": zone.family,
        "fontSize": zone.size,
        "fontWeight": zone.weight,
        "letterSpacing": zone.letter_spacing,
    })
}

/// Replace supported appearance fields while retaining unrecognized theme metadata.
pub(crate) fn overlay_appearance(target: &mut Value, resolved: &Value) {
    if let Some(fields) = resolved.as_object() {
        if !target.is_object() {
            *target = json!({});
        }
        for (key, value) in fields {
            overlay_appearance(&mut target[key], value);
        }
    } else {
        *target = resolved.clone();
    }
}

fn center_name(center: [f32; 2]) -> &'static str {
    match (
        center[0] >= 0.75,
        center[0] <= 0.25,
        center[1] >= 0.75,
        center[1] <= 0.25,
    ) {
        (true, _, true, _) => "right-bottom",
        (true, _, _, true) => "right-top",
        (_, true, true, _) => "left-bottom",
        (_, true, _, true) => "left-top",
        (true, _, _, _) => "right",
        (_, true, _, _) => "left",
        (_, _, true, _) => "bottom",
        (_, _, _, true) => "top",
        _ => "center",
    }
}

fn update_metadata_times(document: &mut Value) {
    let now = now_rfc3339();
    let metadata = document["metadata"]
        .as_object_mut()
        .expect("validated metadata");
    if metadata
        .get("createdAt")
        .and_then(Value::as_str)
        .is_none_or(|value| value.trim().is_empty())
    {
        metadata.insert("createdAt".into(), Value::String(now.clone()));
    }
    metadata.insert("updatedAt".into(), Value::String(now));
}

fn now_rfc3339() -> String {
    let milliseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let days = milliseconds.div_euclid(86_400_000);
    let day_milliseconds = milliseconds.rem_euclid(86_400_000);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = day_milliseconds / 3_600_000;
    let minute = (day_milliseconds % 3_600_000) / 60_000;
    let second = (day_milliseconds % 60_000) / 1_000;
    let millisecond = day_milliseconds % 1_000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millisecond:03}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_files_never_get_a_windows_device_name() {
        for (name, file) in [
            ("Nul", "nul-theme.json"),
            ("COM1", "com1-theme.json"),
            ("Con", "con-theme.json"),
            ("Comet", "comet.json"),
            ("com10", "com10.json"),
        ] {
            assert_eq!(suggested_file_name(name), file);
        }
    }

    #[test]
    fn theme_prompt_examples_import_through_the_current_loader() {
        let guide = include_str!("../assets/prompts/themeprompts.md").replace("\r\n", "\n");
        let examples: Vec<_> = guide
            .split("```json\n")
            .skip(1)
            .map(|block| block.split("\n```").next().unwrap())
            .collect();
        assert_eq!(examples.len(), 3);
        let base = std::env::temp_dir().join(format!(
            "buttonscli-theme-prompt-import-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(base.join("native")),
            base.join("legacy"),
        )
        .unwrap();
        std::fs::create_dir_all(&base).unwrap();
        for (index, text) in examples.iter().enumerate() {
            let path = base.join(format!("example-{index}.json"));
            std::fs::write(&path, text).unwrap();
            let (file, document, _) = import_theme_file(&store, &path).unwrap();
            let parsed = ThemeDefinition::editor_document(&document).unwrap();
            assert_eq!(document["version"], 1);
            assert_eq!(parsed.native_version, Some(1));
            assert_eq!(
                document["theme"]["terminal"]["ansiColors"]
                    .as_object()
                    .unwrap()
                    .len(),
                16
            );
            assert_eq!(
                read_theme_file(&store.profile_dir().join("themes").join(file)).unwrap(),
                document
            );
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    fn roots(label: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "buttonscli-theme-files-{label}-{}-{}",
            std::process::id(),
            now_rfc3339().replace([':', '.'], "-")
        ));
        fs::create_dir_all(&root).unwrap();
        (root.join("native"), root.join("original"))
    }

    #[test]
    fn filenames_are_safe_and_collision_aware() {
        let root = std::env::temp_dir().join(format!(
            "buttonscli-theme-name-test-{}-{}",
            std::process::id(),
            now_rfc3339().replace([':', '.'], "-")
        ));
        fs::create_dir_all(&root).unwrap();
        assert_eq!(
            suggested_file_name("  Night Sky / KR  "),
            "night-sky-kr.json"
        );
        assert_eq!(suggested_file_name("  你好  "), "custom-theme.json");
        fs::write(root.join("night-sky-kr.json"), b"reserved").unwrap();
        assert_eq!(
            unique_file_name(&root, "Night Sky / KR"),
            "night-sky-kr-2.json"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn starter_document_is_versioned_and_keeps_the_loaded_visual_data() {
        let theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        let mut document = document_from_theme(&theme, "My Copy");
        validate_personal_document(&document).unwrap();
        assert_eq!(document["metadata"]["name"], "My Copy");
        assert_eq!(document["theme"]["terminal"]["background"], "#100f15");
        assert_eq!(
            document["theme"]["terminal"]["ansiColors"]["red"],
            "#cd3131"
        );
        assert_eq!(
            document["theme"]["app"]["shell"]["paneDivider"]["thickness"],
            2.0
        );
        let mut catalog = crate::theme::ThemeCatalog::load();
        let id = catalog
            .preview_personal_document("test-profile", "my-copy", &document)
            .unwrap();
        let parsed = catalog.get(&id);
        assert_eq!(parsed.native_version, Some(1));
        assert_eq!(
            parsed.terminal_colors.background,
            theme.terminal_colors.background
        );
        assert_eq!(parsed.terminal_colors.red, theme.terminal_colors.red);
        assert_eq!(parsed.pane_divider.thickness, theme.pane_divider.thickness);
        let mut future = parsed.clone();
        future.native_version = Some(2);
        let future_document = document_from_theme(&future, "Native v2");
        assert_eq!(
            crate::theme::ThemeDefinition::editor_document(&future_document)
                .unwrap()
                .native_version,
            Some(2)
        );
        let bytes = encoded_theme(&mut document).unwrap();
        let round_trip: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(round_trip["metadata"]["createdAt"]
            .as_str()
            .unwrap()
            .contains('T'));
        assert!(round_trip["metadata"]["updatedAt"]
            .as_str()
            .unwrap()
            .contains('Z'));
    }

    #[test]
    fn encoding_preserves_unknown_visual_fields() {
        let mut document = json!({
            "version": 1,
            "metadata": { "id": "night", "name": "Night", "description": "" },
            "theme": { "app": { "shell": { "futureShellOption": { "keep": true } } } },
            "effects": { "futureEffect": [1, 2, 3] },
            "futureRoot": "still here"
        });
        let bytes = encoded_theme(&mut document).unwrap();
        let round_trip: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(round_trip["futureRoot"], "still here");
        assert_eq!(
            round_trip["theme"]["app"]["shell"]["futureShellOption"]["keep"],
            true
        );
        assert_eq!(round_trip["effects"]["futureEffect"], json!([1, 2, 3]));
    }

    #[test]
    fn import_export_preserves_unknown_fields_and_never_overwrites() {
        let (native, original) = roots("roundtrip");
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(native.clone()),
            original,
        )
        .unwrap();
        let source = native.parent().unwrap().join("source.json");
        let theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        let mut document = document_from_theme(&theme, "Night Sky");
        document["futureRoot"] = json!({"preserve": true});
        fs::write(&source, serde_json::to_vec(&document).unwrap()).unwrap();

        let (first, first_doc, _) = import_theme_file(&store, &source).unwrap();
        let (second, _, _) = import_theme_file(&store, &source).unwrap();
        assert_eq!(first, "night-sky.json");
        assert_eq!(second, "night-sky-2.json");
        assert_eq!(first_doc["futureRoot"]["preserve"], true);

        let mut catalog = crate::theme::ThemeCatalog::load();
        assert!(catalog
            .load_personal(store.profile_name(), &store.profile_dir())
            .is_empty());
        assert_eq!(
            catalog
                .personal_document("personal:default:night-sky")
                .unwrap()["futureRoot"]["preserve"],
            true
        );

        let export = native.parent().unwrap().join("exported-theme.json");
        let mut export_doc = first_doc;
        assert_eq!(export_theme_file(&export, &mut export_doc).unwrap(), export);
        assert!(export_theme_file(&export, &mut export_doc)
            .unwrap_err()
            .contains("already exists"));
        fs::remove_dir_all(native.parent().unwrap()).unwrap();
    }

    #[test]
    fn imports_check_the_format_and_report_what_is_ignored() {
        let (native, original) = roots("format");
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(native.clone()),
            original,
        )
        .unwrap();
        let source = native.parent().unwrap().join("source.json");
        let theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        let mut document = document_from_theme(&theme, "Checked");

        // A newer format is refused with the reason, and nothing is saved.
        let mut newer = document.clone();
        newer["version"] = json!(2);
        fs::write(&source, serde_json::to_vec(&newer).unwrap()).unwrap();
        let error = import_theme_file(&store, &source).unwrap_err();
        assert!(
            error.contains("made by a newer ButtonsCLI (theme format 2"),
            "{error}"
        );
        assert!(!store
            .profile_dir()
            .join("themes")
            .join("checked.json")
            .exists());

        // No version: read as format 1 and saved with the version written.
        document.as_object_mut().unwrap().remove("version");
        document["theme"]["terminal"]["background"] = json!("#12345");
        fs::write(&source, serde_json::to_vec(&document).unwrap()).unwrap();
        let (file, imported, report) = import_theme_file(&store, &source).unwrap();
        assert_eq!(imported["version"], 1);
        let saved = read_theme_file(&store.profile_dir().join("themes").join(&file)).unwrap();
        assert_eq!(saved["version"], 1);
        assert!(report.errors.is_empty());
        let warnings: Vec<String> = report.warnings.iter().map(ToString::to_string).collect();
        assert!(warnings.contains(
            &"theme.terminal.background: \"#12345\" is not a #rrggbb color; the default color is used"
                .to_owned()
        ));

        // A newer personal file is skipped with the reason; startup goes on.
        fs::write(
            store.profile_dir().join("themes").join("future.json"),
            serde_json::to_vec(&newer).unwrap(),
        )
        .unwrap();
        let mut catalog = crate::theme::ThemeCatalog::load();
        let skipped = catalog.load_personal(store.profile_name(), &store.profile_dir());
        assert_eq!(skipped.len(), 1, "{skipped:?}");
        assert!(skipped[0].starts_with("future.json: this theme was made by a newer ButtonsCLI"));
        assert!(catalog
            .personal_document("personal:default:checked")
            .is_some());
        fs::remove_dir_all(native.parent().unwrap()).unwrap();
    }

    #[test]
    fn exported_personal_themes_keep_repeating_gradient_modes() {
        let mut theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        for (geometry, expected) in [
            (
                GradientGeometry::RepeatingLinear {
                    angle_degrees: 42.0,
                },
                "repeating-linear",
            ),
            (
                GradientGeometry::RepeatingRadial { center: [1.0, 0.0] },
                "repeating-radial",
            ),
            (
                GradientGeometry::RepeatingConic {
                    center: [1.0, 0.0],
                    angle_degrees: 42.0,
                },
                "repeating-conic",
            ),
        ] {
            theme.effects.gradient_geometry = geometry;
            let document = document_from_theme(&theme, "Repeat");
            assert_eq!(document["theme"]["terminal"]["gradientType"], expected);
        }
    }

    #[test]
    fn exported_personal_themes_keep_row_banding_configuration() {
        let mut theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        theme.effects.row_banding_enabled = true;
        theme.effects.row_banding_color = egui::Color32::from_rgb(0x12, 0x34, 0x56);
        theme.effects.row_banding_opacity = 0.12;

        let document = document_from_theme(&theme, "Bands");
        assert_eq!(document["effects"]["rowBandingEnabled"], true);
        assert_eq!(document["effects"]["rowBandingColor"], "#123456");
        assert_eq!(document["effects"]["rowBandingOpacity"], 12.0);
    }

    #[test]
    fn exported_personal_themes_keep_simple_noise_configuration() {
        let mut theme = crate::theme::ThemeCatalog::load().get("basic2").clone();
        theme.effects.simple_noise_enabled = true;
        theme.effects.simple_noise_amount = 0.24;
        theme.effects.simple_noise_resolution = 0.5;
        theme.effects.simple_noise_fps = 30;
        theme.effects.simple_noise_min_brightness = 0.32;
        theme.effects.simple_noise_max_brightness = 0.68;
        theme.effects.simple_noise_idle_enabled = true;
        theme.effects.simple_noise_idle_amount = 0.5;
        theme.effects.simple_noise_idle_delay_seconds = 45.0;
        theme.effects.simple_noise_idle_ramp_seconds = 8.0;

        let document = document_from_theme(&theme, "Noise");
        assert_eq!(document["effects"]["simpleNoiseEnabled"], true);
        assert_eq!(document["effects"]["simpleNoiseAmount"], 24.0);
        assert_eq!(document["effects"]["simpleNoiseResolution"], 50.0);
        assert_eq!(document["effects"]["simpleNoiseFps"], 30);
        assert_eq!(document["effects"]["simpleNoiseMinBrightness"], 32.0);
        assert_eq!(document["effects"]["simpleNoiseMaxBrightness"], 68.0);
        assert_eq!(document["effects"]["simpleNoiseIdleEnabled"], true);
        assert_eq!(document["effects"]["simpleNoiseIdleAmount"], 50.0);
        assert_eq!(document["effects"]["simpleNoiseIdleDelaySeconds"], 45.0);
        assert_eq!(document["effects"]["simpleNoiseIdleRampSeconds"], 8.0);
    }

    #[test]
    fn concurrent_save_collision_uses_a_new_profile_filename() {
        let (native, original) = roots("save-collision");
        let store =
            NativeStore::open(crate::storage::paths::NativeDataRoot(native), original).unwrap();
        let occupied = r#"{"reserved":true}"#;
        store
            .write_theme_file("night.json", occupied.as_bytes(), false)
            .unwrap();
        let mut document = crate::theme_generation::tests::base_document();
        document["metadata"]["id"] = json!("aurora");
        let saved = save_theme_document(&store, "night.json", "Night", &mut document).unwrap();
        assert_eq!(saved, "night-2.json");
        assert_eq!(
            fs::read(store.profile_dir().join("themes/night.json")).unwrap(),
            occupied.as_bytes()
        );
        let written: Value = serde_json::from_slice(
            &fs::read(store.profile_dir().join("themes/night-2.json")).unwrap(),
        )
        .unwrap();
        // The copy names its own file, not its source or the taken name.
        assert_eq!(written["metadata"]["id"], "night-2");
        assert_eq!(document["metadata"]["id"], "night-2");
        fs::remove_dir_all(store.native_root().parent().unwrap()).unwrap();
    }
}
