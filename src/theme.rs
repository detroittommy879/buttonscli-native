use crate::fonts::{self, FontZone, Typography};
use egui::Color32;
#[cfg(not(target_arch = "wasm32"))]
use egui_term::{ColorPalette, TerminalTheme};
use serde_json::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/bundled_themes.rs"));
const LEGACY_CODE_THEMES_JSON: &str = include_str!("../assets/generated/legacy-code-themes.json");

#[derive(Clone, Debug)]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: ThemeSource,
    /// Native authoring generation; absent for original legacy documents.
    pub native_version: Option<u64>,
    pub colors: AppColors,
    pub pane_divider: PaneDividerTheme,
    pub terminal_colors: TerminalColors,
    /// Retained compatibility metadata for a legacy shader request. This is not rendered.
    pub legacy_shader_requested: bool,
    pub effects: TerminalEffects,
    pub typography: Option<Typography>,
    /// Custom text backing colors (`terminal.textBacking`); `None` follows
    /// the global Text backing settings.
    pub text_backing: Option<TextBackingColors>,
    /// Set on a personal file that only keeps unsaved edits
    /// (`metadata.editOf`): the ID of the theme they were made to, or empty
    /// when it has none. Such files are never listed as themes.
    pub edit_of: Option<String>,
    /// What it is about, for the Library's folders (`theme_topics`).
    pub(crate) topics: Vec<crate::theme_topics::Topic>,
    /// The shipped set it belongs to (`metadata.set`), with its own section
    /// in the Library.
    pub(crate) set: Option<String>,
    /// When it was last saved (`metadata.updatedAt`, else `createdAt`), as
    /// the file's own ISO text, which sorts by time.
    pub(crate) saved_at: Option<String>,
}

/// How custom text backing colors are laid out (see egui_term's renderer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextBackingStyle {
    #[default]
    Vertical,
    Horizontal,
    Lines,
    Rings,
}

impl TextBackingStyle {
    pub const ALL: [Self; 4] = [Self::Vertical, Self::Horizontal, Self::Lines, Self::Rings];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
            Self::Lines => "lines",
            Self::Rings => "rings",
        }
    }

    pub fn parse(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|style| style.as_str().eq_ignore_ascii_case(text.trim()))
            .unwrap_or_default()
    }

    /// English UI label (translated at the display site).
    pub fn label(self) -> &'static str {
        match self {
            Self::Vertical => "Gradient top to bottom",
            Self::Horizontal => "Gradient left to right",
            Self::Lines => "One color per line",
            Self::Rings => "Outline rings",
        }
    }
}

/// How outline rings are drawn. Stored as `rings` next to the colors, in
/// theme JSON and in `Preferences::text_backing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RingOptions {
    /// 0 = hard bands, 100 = each ring fades into the next.
    pub blend: u8,
    /// Times the color list repeats outward (1–4).
    pub repeat: u8,
    /// Percent the outermost ring is narrower than the first (0–90).
    pub taper: u8,
    /// Points of plain backing between the text and the first ring (0–12).
    pub gap: u8,
    pub round: bool,
    /// Last color innermost.
    pub reverse: bool,
    /// Tenths of a ring per second the colors move outward (negative:
    /// inward), scaled by Motion; 0 = still.
    pub flow: i8,
    /// Points over which the text's own backing color fades into the
    /// rings (0–24); 0 = a hard edge around the text panel.
    pub fade: u8,
    /// Follow the shapes of the letters instead of a box around them.
    pub letters: bool,
}

impl Default for RingOptions {
    fn default() -> Self {
        Self {
            blend: 100,
            repeat: 1,
            taper: 0,
            gap: 0,
            round: false,
            reverse: false,
            flow: 0,
            fade: 6,
            letters: true,
        }
    }
}

impl RingOptions {
    pub const MAX_FLOW: i8 = 30;

    pub fn normalized(mut self) -> Self {
        self.blend = self.blend.min(100);
        self.repeat = self.repeat.clamp(1, 4);
        self.taper = self.taper.min(90);
        self.gap = self.gap.min(12);
        self.fade = self.fade.min(24);
        self.flow = self.flow.clamp(-Self::MAX_FLOW, Self::MAX_FLOW);
        self
    }
}

/// Up to eight custom backing colors with a layout. Stored in theme JSON as
/// `terminal.textBacking: { colors: ["#rrggbb", …], style, ringWidth, rings }`
/// and in `Preferences::text_backing` for all panes.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBackingColors {
    pub colors: Vec<Color32>,
    pub style: TextBackingStyle,
    pub ring_width: f32,
    pub rings: RingOptions,
}

impl TextBackingColors {
    pub const MAX_COLORS: usize = 8;

    pub fn from_value(value: &Value) -> Option<Self> {
        let colors: Vec<Color32> = value
            .get("colors")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .filter_map(parse_color)
            .take(Self::MAX_COLORS)
            .collect();
        if colors.is_empty() {
            return None;
        }
        Some(Self {
            colors,
            style: value
                .get("style")
                .and_then(Value::as_str)
                .map(TextBackingStyle::parse)
                .unwrap_or_default(),
            ring_width: value
                .get("ringWidth")
                .and_then(Value::as_f64)
                .filter(|width| width.is_finite())
                .map_or(3.0, |width| width.clamp(1.0, 24.0) as f32),
            // A bad value in one option only resets the ring options.
            rings: value
                .get("rings")
                .and_then(|rings| serde_json::from_value::<RingOptions>(rings.clone()).ok())
                .unwrap_or_default()
                .normalized(),
        })
    }

    pub fn to_value(&self) -> Value {
        let mut value = serde_json::json!({
            "colors": self.colors.iter().map(|color| to_hex(*color)).collect::<Vec<_>>(),
            "style": self.style.as_str(),
            "ringWidth": self.ring_width,
        });
        if self.rings != RingOptions::default() {
            value["rings"] = serde_json::json!(self.rings);
        }
        value
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSource {
    Native,
    LegacyBundle,
    LegacyBuiltIn,
    Personal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneDividerTheme {
    pub color: Color32,
    pub thickness: f32,
}

impl ThemeDefinition {
    /// The file only keeps unsaved edits; lists, Shuffle and Random skip it.
    pub fn is_edit(&self) -> bool {
        self.edit_of.is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn editor_document(document: &Value) -> Result<Self, serde_json::Error> {
        parse_legacy_value("editor", document, ThemeSource::Personal)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn terminal(&self) -> TerminalTheme {
        TerminalTheme::new(Box::new(self.terminal_colors.palette()))
    }
}

#[derive(Clone, Debug)]
pub struct ThemeCatalog {
    themes: Vec<ThemeDefinition>,
    #[cfg(not(target_arch = "wasm32"))]
    personal_documents: std::collections::BTreeMap<String, Value>,
}

impl ThemeCatalog {
    pub fn load() -> Self {
        let mut themes = native_themes();
        for (file_id, json) in BUNDLED_THEME_JSON {
            match parse_legacy_theme(file_id, json) {
                Ok(theme) => themes.push(theme),
                Err(error) => log::warn!("could not load bundled theme {file_id}: {error}"),
            }
        }
        match serde_json::from_str::<Value>(LEGACY_CODE_THEMES_JSON) {
            Ok(Value::Array(documents)) => {
                for document in documents {
                    let id = string_at(&document["metadata"], "id").unwrap_or("legacy-theme");
                    match parse_legacy_value(id, &document, ThemeSource::LegacyBuiltIn) {
                        Ok(theme) => themes.push(theme),
                        Err(error) => log::warn!("could not load legacy built-in {id}: {error}"),
                    }
                }
            }
            Ok(_) => log::warn!("legacy code theme catalog is not an array"),
            Err(error) => log::warn!("could not load legacy code theme catalog: {error}"),
        }
        Self {
            themes,
            #[cfg(not(target_arch = "wasm32"))]
            personal_documents: std::collections::BTreeMap::new(),
        }
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn import_browser_document(&mut self, document: &Value) -> Result<String, String> {
        validate_personal_document(document)?;
        let source_id = document["metadata"]["id"].as_str().unwrap();
        let identity = format!("browser:{source_id}");
        let mut theme = parse_legacy_value(source_id, document, ThemeSource::Personal)
            .map_err(|error| error.to_string())?;
        theme.id.clone_from(&identity);
        if let Some(existing) = self.themes.iter_mut().find(|theme| theme.id == identity) {
            *existing = theme;
        } else {
            self.themes.push(theme);
        }
        Ok(identity)
    }

    pub fn all(&self) -> &[ThemeDefinition] {
        &self.themes
    }

    pub fn get(&self, id: &str) -> &ThemeDefinition {
        self.themes
            .iter()
            .find(|theme| theme.id == id)
            .unwrap_or(&self.themes[0])
    }

    pub fn legacy_count(&self) -> usize {
        self.themes
            .iter()
            .filter(|theme| {
                matches!(
                    theme.source,
                    ThemeSource::LegacyBundle | ThemeSource::LegacyBuiltIn
                )
            })
            .count()
    }

    pub fn bundle_count(&self) -> usize {
        self.themes
            .iter()
            .filter(|theme| theme.source == ThemeSource::LegacyBundle)
            .count()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_personal(&mut self, profile: &str, profile_dir: &Path) -> Vec<String> {
        self.themes
            .retain(|theme| theme.source != ThemeSource::Personal);
        self.personal_documents.clear();
        let themes_dir = profile_dir.join("themes");
        if !themes_dir.exists() {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        let canonical_profile = match profile_dir.canonicalize() {
            Ok(path) => path,
            Err(error) => return vec![format!("could not resolve profile directory: {error}")],
        };
        let canonical_themes = match themes_dir.canonicalize() {
            Ok(path) if path.starts_with(&canonical_profile) => path,
            Ok(_) => return vec!["personal themes directory escapes the native profile".into()],
            Err(error) => return vec![format!("could not resolve themes directory: {error}")],
        };
        let entries = match std::fs::read_dir(&themes_dir) {
            Ok(entries) => entries,
            Err(error) => return vec![format!("could not list personal themes: {error}")],
        };
        let mut paths: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
            .collect();
        paths.sort();
        for path in paths {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("theme.json");
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("theme");
            let identity = format!("personal:{profile}:{stem}");
            let result = (|| -> Result<(ThemeDefinition, Value), String> {
                let resolved = path.canonicalize().map_err(|error| error.to_string())?;
                if !resolved.starts_with(&canonical_themes) {
                    return Err("file escapes the themes directory".into());
                }
                let metadata = std::fs::metadata(&path).map_err(|error| error.to_string())?;
                if metadata.len() > 2 * 1024 * 1024 {
                    return Err("file exceeds 2 MiB".into());
                }
                let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
                if bytes.len() > 2 * 1024 * 1024 {
                    return Err("file exceeds 2 MiB".into());
                }
                let document: Value =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                // A newer file is refused here and never rewritten (the
                // store will not save over it either).
                let (document, changes) = crate::look_format::upgrade_theme_document(document)
                    .map_err(|error| error.to_string())?;
                validate_personal_document(&document)?;
                // Usable with something ignored: say so in the log only;
                // it must never block startup.
                let report = crate::look_format::validate_theme_document(&document);
                if !report.warnings.is_empty() {
                    tracing::warn!("personal theme {file_name}: {}", report.summary(5));
                }
                if !changes.is_empty() {
                    tracing::info!("personal theme {file_name}: {}", changes.join("; "));
                }
                let mut theme = parse_legacy_value(stem, &document, ThemeSource::Personal)
                    .map_err(|error| error.to_string())?;
                theme.id = identity.clone();
                Ok((theme, document))
            })();
            match result {
                Ok((theme, document)) => {
                    self.personal_documents.insert(identity, document);
                    self.themes.push(theme);
                }
                Err(error) => warnings.push(format!("{file_name}: {error}")),
            }
        }
        warnings
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn personal_document(&self, id: &str) -> Option<&Value> {
        self.personal_documents.get(id)
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn preview_personal_document(
        &mut self,
        profile: &str,
        file_stem: &str,
        document: &Value,
    ) -> Result<String, String> {
        let identity = format!("personal:{profile}:{file_stem}");
        self.preview_document(identity, file_stem, document)
    }

    /// The editor draft as a theme for its live preview. Not added to the
    /// catalog: the preview lives in the editor session only. Its ID,
    /// `preview:<profile>:<stem>`, is never stored anywhere.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn editor_preview(
        profile: &str,
        file_stem: &str,
        document: &Value,
    ) -> Result<ThemeDefinition, String> {
        validate_personal_document(document)?;
        let mut theme = parse_legacy_value(file_stem, document, ThemeSource::Personal)
            .map_err(|error| error.to_string())?;
        theme.id = format!("preview:{profile}:{file_stem}");
        Ok(theme)
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn preview_document(
        &mut self,
        identity: String,
        file_stem: &str,
        document: &Value,
    ) -> Result<String, String> {
        validate_personal_document(document)?;
        let mut theme = parse_legacy_value(file_stem, document, ThemeSource::Personal)
            .map_err(|error| error.to_string())?;
        theme.id.clone_from(&identity);
        if let Some(existing) = self.themes.iter_mut().find(|theme| theme.id == identity) {
            *existing = theme;
        } else {
            self.themes.push(theme);
        }
        Ok(identity)
    }
}

/// The checks a saved theme document must pass (`look_format`): a format
/// this app reads, a metadata id and name, and `theme`/`effects` objects.
/// Whether a checked personal theme document also parses as the loader
/// parses it (`file_repair` uses it to say a fixed file will load).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_personal_theme(document: &Value) -> Result<(), String> {
    parse_legacy_value("check", document, ThemeSource::Personal)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(crate) fn validate_personal_document(document: &Value) -> Result<(), String> {
    let errors = crate::look_format::theme_document_errors(document);
    if errors.is_empty() {
        return Ok(());
    }
    Err(errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; "))
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppColors {
    pub canvas: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_alt: Color32,
    pub warning: Color32,
    pub tabs_background: Color32,
    pub tabs_idle: Color32,
    pub tabs_active: Color32,
    pub tabs_border: Color32,
    pub dock_background: Color32,
    pub dock_button: Color32,
    pub dock_button_hover: Color32,
    pub dock_button_text: Color32,
    pub settings_background: Color32,
    pub status_background: Color32,
    pub status_text: Color32,
    pub status_border: Color32,
}

#[derive(Clone, Debug)]
pub struct TerminalColors {
    pub foreground: String,
    pub background: String,
    pub black: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
    pub magenta: String,
    pub cyan: String,
    pub white: String,
    pub bright_black: String,
    pub bright_red: String,
    pub bright_green: String,
    pub bright_yellow: String,
    pub bright_blue: String,
    pub bright_magenta: String,
    pub bright_cyan: String,
    pub bright_white: String,
}

#[derive(Clone, Debug)]
pub struct TerminalEffects {
    pub shader_background: Option<ShaderBackground>,
    pub gradient: Option<[Color32; 4]>,
    pub gradient_geometry: GradientGeometry,
    pub gradient_animation: bool,
    pub master_disabled: bool,
    pub static_opacity: f32,
    pub static_density: f32,
    pub static_intensity: f32,
    pub static_amplitude: f32,
    pub static_brightness: f32,
    pub scanlines_strength: f32,
    pub scanlines_period: f32,
    pub row_banding_enabled: bool,
    pub row_banding_color: Color32,
    pub row_banding_opacity: f32,
    pub simple_noise_enabled: bool,
    pub simple_noise_amount: f32,
    pub simple_noise_resolution: f32,
    pub simple_noise_fps: u32,
    pub simple_noise_min_brightness: f32,
    pub simple_noise_max_brightness: f32,
    pub simple_noise_idle_enabled: bool,
    pub simple_noise_idle_amount: f32,
    pub simple_noise_idle_delay_seconds: f32,
    pub simple_noise_idle_ramp_seconds: f32,
}

impl Default for TerminalEffects {
    fn default() -> Self {
        Self {
            shader_background: None,
            gradient: None,
            gradient_geometry: GradientGeometry::default(),
            gradient_animation: false,
            master_disabled: false,
            static_opacity: 0.0,
            static_density: 0.2,
            static_intensity: 0.5,
            static_amplitude: 0.5,
            static_brightness: 0.42,
            scanlines_strength: 0.0,
            scanlines_period: 4.0,
            row_banding_enabled: false,
            row_banding_color: Color32::from_rgb(0, 255, 68),
            row_banding_opacity: 0.06,
            simple_noise_enabled: false,
            simple_noise_amount: 0.24,
            simple_noise_resolution: 0.5,
            simple_noise_fps: 24,
            simple_noise_min_brightness: 0.32,
            simple_noise_max_brightness: 0.68,
            simple_noise_idle_enabled: false,
            simple_noise_idle_amount: 0.5,
            simple_noise_idle_delay_seconds: 60.0,
            simple_noise_idle_ramp_seconds: 6.0,
        }
    }
}

/// Versioned backgrounds. Custom expressions use a bounded, resource-free dialect.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ShaderBackground {
    pub version: u32,
    pub preset: String,
    pub strength: f32,
    pub speed: f32,
    pub scale: f32,
    pub animated: bool,
    /// This shader's own c1–c5 (older themes have three). Kept while
    /// `theme_colors` is on, so switching back restores them.
    pub colors: Option<Vec<String>>,
    /// Use the theme's colors even when `colors` holds the shader's own.
    pub theme_colors: bool,
    pub custom: Option<CustomShader>,
}

/// Most colors a shader gets (c1–c5).
pub const MAX_SHADER_COLORS: usize = 5;

/// A shader kept in the Pattern picker's list, with the colors it was saved with.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedShader {
    #[serde(flatten)]
    pub shader: CustomShader,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ShaderVariable {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

impl Default for ShaderVariable {
    fn default() -> Self {
        Self {
            name: "amount".into(),
            min: 0.0,
            max: 10.0,
            value: 3.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CustomShader {
    /// Stable identity in the saved shader list: kept when the shader is
    /// renamed or copied into a theme, new for a fork. Empty for code that
    /// was never saved to the list (and for files from before IDs).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What the AI (or the user) called it; shown in the Style picker.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub expression: String,
    pub variables: Vec<ShaderVariable>,
    /// p.y grows upward, like most shader examples. Off keeps screen order
    /// (y grows downward), which older code was written against.
    pub y_up: bool,
}

impl CustomShader {
    /// The same saved shader: the same ID when both have one, else the same
    /// name and code (copies from before IDs).
    pub fn same_as(&self, other: &Self) -> bool {
        if !self.id.is_empty() && !other.id.is_empty() {
            return self.id == other.id;
        }
        self.same_code(other)
    }

    /// The same name and code, whatever the IDs say. Use this to ask "is
    /// this exact code saved?": an edited copy keeps its ID.
    pub fn same_code(&self, other: &Self) -> bool {
        self.name == other.name
            && self.expression == other.expression
            && self.variables == other.variables
            && self.y_up == other.y_up
    }

    /// An ID from the name and code, the same on every run: given to saved
    /// shaders from before IDs, so their theme copies still match them.
    pub fn code_id(&self) -> String {
        // FNV-1a, 64 bit.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.name.bytes().chain([0]).chain(self.expression.bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("shader-{hash:016x}")
    }
}

impl Default for CustomShader {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            expression: "mix(c1, c2, 0.5 + 0.5 * sin(p.x * amount + t))".into(),
            variables: vec![ShaderVariable::default()],
            y_up: true,
        }
    }
}

impl Default for ShaderBackground {
    fn default() -> Self {
        Self {
            version: 1,
            preset: "aurora".into(),
            strength: 0.35,
            speed: 0.3,
            scale: 1.0,
            animated: true,
            colors: None,
            theme_colors: false,
            custom: None,
        }
    }
}

/// Largest custom shader body a theme may carry (bytes).
pub const MAX_CUSTOM_SHADER_BYTES: usize = 4096;

impl ShaderBackground {
    // Order is the GPU preset index; keep existing entries stable.
    pub const PRESETS: &'static [(&'static str, &'static str)] = &[
        ("aurora", "Aurora"),
        ("ink", "Flowing ink"),
        ("waves", "Waves"),
        ("nebula", "Nebula"),
        ("starfield", "Starfield"),
        ("circuit", "Circuit"),
        ("caustics", "Water caustics"),
        ("prism", "Prism ribbons"),
        ("lava", "Lava lamp"),
        ("kaleidoscope", "Kaleidoscope"),
        ("rainbow", "Rainbow mist"),
        ("tunnel", "Chromatic tunnel"),
        ("fireflies", "Fireflies"),
        ("sunset", "Sunset dunes"),
        ("ocean", "Ocean currents"),
        ("hex", "Hex bloom"),
        ("silk", "Electric silk"),
        // Full-spectrum presets choose their own colors (index 17 onward).
        ("plasma", "Neon plasma"),
        ("synthwave", "Synthwave"),
        ("curtains", "Rainbow curtains"),
        ("galaxy", "Galaxy swirl"),
        ("candy", "Candy stripes"),
        ("glass", "Stained glass"),
        ("liquid", "Liquid rainbow"),
        ("disco", "Disco dots"),
        ("rings", "Rainbow rings"),
        ("fireice", "Fire and ice"),
        ("jellyfish", "Jellyfish"),
        ("pixelrain", "Pixel rain"),
        ("opal", "Opal"),
        ("tropical", "Tropical"),
        ("cosmic", "Cosmic dust"),
        ("vhs", "VHS tape"),
        ("crt", "CRT static"),
    ];

    /// First preset that ignores c1–c3 and draws its own full-spectrum colors.
    pub const FIRST_VIVID: usize = 17;
    /// Slider and file limits. Strength 1.0 lets a bright shader cover the
    /// theme background completely; text keeps its own colors on top.
    pub const STRENGTH: std::ops::RangeInclusive<f32> = 0.0..=1.0;
    pub const SPEED: std::ops::RangeInclusive<f32> = 0.0..=6.0;
    pub const SCALE: std::ops::RangeInclusive<f32> = 0.1..=10.0;

    pub fn preset_index(&self) -> Option<usize> {
        Self::PRESETS.iter().position(|(id, _)| *id == self.preset)
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let mut shader: Self = serde_json::from_value(value.clone()).ok()?;
        if shader.version != 1
            || shader.preset_index().is_none()
            || ![shader.strength, shader.speed, shader.scale]
                .into_iter()
                .all(f32::is_finite)
        {
            return None;
        }
        shader.strength = shader
            .strength
            .clamp(*Self::STRENGTH.start(), *Self::STRENGTH.end());
        shader.speed = shader.speed.clamp(*Self::SPEED.start(), *Self::SPEED.end());
        shader.scale = shader.scale.clamp(*Self::SCALE.start(), *Self::SCALE.end());
        if shader.colors.as_ref().is_some_and(|colors| {
            colors.is_empty()
                || colors.len() > MAX_SHADER_COLORS
                || colors.iter().any(|color| parse_color(color).is_none())
        }) {
            return None;
        }
        if let Some(custom) = &mut shader.custom {
            if custom.expression.len() > MAX_CUSTOM_SHADER_BYTES || custom.variables.len() > 4 {
                return None;
            }
            for variable in &mut custom.variables {
                if ![variable.min, variable.max, variable.value]
                    .into_iter()
                    .all(f32::is_finite)
                    || variable.min >= variable.max
                    || variable.min < -100.0
                    || variable.max > 100.0
                {
                    return None;
                }
                variable.value = variable.value.clamp(variable.min, variable.max);
            }
        }
        Some(shader)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientGeometry {
    Linear {
        angle_degrees: f32,
    },
    RepeatingLinear {
        angle_degrees: f32,
    },
    Radial {
        center: [f32; 2],
    },
    RepeatingRadial {
        center: [f32; 2],
    },
    Conic {
        center: [f32; 2],
        angle_degrees: f32,
    },
    RepeatingConic {
        center: [f32; 2],
        angle_degrees: f32,
    },
}

impl Default for GradientGeometry {
    fn default() -> Self {
        Self::Linear {
            angle_degrees: 135.0,
        }
    }
}

impl TerminalColors {
    #[cfg(not(target_arch = "wasm32"))]
    fn palette(&self) -> ColorPalette {
        ColorPalette {
            foreground: self.foreground.clone(),
            background: self.background.clone(),
            black: self.black.clone(),
            red: self.red.clone(),
            green: self.green.clone(),
            yellow: self.yellow.clone(),
            blue: self.blue.clone(),
            magenta: self.magenta.clone(),
            cyan: self.cyan.clone(),
            white: self.white.clone(),
            bright_black: self.bright_black.clone(),
            bright_red: self.bright_red.clone(),
            bright_green: self.bright_green.clone(),
            bright_yellow: self.bright_yellow.clone(),
            bright_blue: self.bright_blue.clone(),
            bright_magenta: self.bright_magenta.clone(),
            bright_cyan: self.bright_cyan.clone(),
            bright_white: self.bright_white.clone(),
            bright_foreground: Some(self.bright_white.clone()),
            dim_foreground: self.bright_black.clone(),
            dim_black: self.background.clone(),
            dim_red: dim_hex(&self.red),
            dim_green: dim_hex(&self.green),
            dim_yellow: dim_hex(&self.yellow),
            dim_blue: dim_hex(&self.blue),
            dim_magenta: dim_hex(&self.magenta),
            dim_cyan: dim_hex(&self.cyan),
            dim_white: dim_hex(&self.white),
        }
    }
}

fn native_themes() -> Vec<ThemeDefinition> {
    [
        (
            "midnight",
            "Midnight",
            [9, 12, 22],
            [16, 21, 37],
            [56, 189, 248],
        ),
        (
            "cyber-rose",
            "Cyber Rose",
            [17, 8, 23],
            [31, 13, 40],
            [244, 114, 182],
        ),
        ("aurora", "Aurora", [5, 19, 24], [8, 35, 40], [45, 212, 191]),
        (
            "graphite",
            "Graphite",
            [18, 18, 20],
            [27, 28, 31],
            [96, 165, 250],
        ),
    ]
    .into_iter()
    .map(|(id, name, canvas, panel, accent)| {
        let canvas = rgb(canvas);
        let panel = rgb(panel);
        let accent = rgb(accent);
        let colors = AppColors {
            canvas,
            panel,
            raised: mix(panel, Color32::WHITE, 0.08),
            border: mix(panel, Color32::WHITE, 0.2),
            text: Color32::from_rgb(226, 232, 240),
            muted: Color32::from_rgb(139, 151, 171),
            accent,
            accent_hover: mix(accent, Color32::WHITE, 0.18),
            accent_alt: Color32::from_rgb(192, 132, 252),
            warning: Color32::from_rgb(251, 191, 36),
            tabs_background: panel,
            tabs_idle: mix(panel, Color32::WHITE, 0.06),
            tabs_active: canvas,
            tabs_border: accent,
            dock_background: panel,
            dock_button: mix(panel, Color32::WHITE, 0.08),
            dock_button_hover: mix(panel, Color32::WHITE, 0.16),
            dock_button_text: Color32::from_rgb(218, 226, 242),
            settings_background: panel,
            status_background: mix(panel, Color32::WHITE, 0.06),
            status_text: Color32::from_rgb(139, 151, 171),
            status_border: mix(panel, Color32::WHITE, 0.2),
        };
        ThemeDefinition {
            id: id.into(),
            name: name.into(),
            description: "Native ButtonsCLI foundation theme".into(),
            source: ThemeSource::Native,
            native_version: Some(1),
            terminal_colors: terminal_from_app(&colors),
            legacy_shader_requested: false,
            effects: TerminalEffects::default(),
            colors,
            pane_divider: PaneDividerTheme {
                color: accent,
                thickness: 2.0,
            },
            typography: None,
            text_backing: None,
            edit_of: None,
            topics: crate::theme_topics::from_text(name, ""),
            set: None,
            saved_at: None,
        }
    })
    .collect()
}

/// Parses a theme file the way `assets/themes/` files are loaded.
pub(crate) fn parse_bundled_theme(file_id: &str, json: &str) -> Result<ThemeDefinition, String> {
    parse_legacy_theme(file_id, json).map_err(|error| error.to_string())
}

fn parse_legacy_theme(file_id: &str, json: &str) -> Result<ThemeDefinition, serde_json::Error> {
    let document: Value = serde_json::from_str(json)?;
    parse_legacy_value(file_id, &document, ThemeSource::LegacyBundle)
}

fn parse_legacy_value(
    file_id: &str,
    document: &Value,
    source: ThemeSource,
) -> Result<ThemeDefinition, serde_json::Error> {
    let theme = &document["theme"];
    let shell = &theme["app"]["shell"];
    let tabs = &theme["app"]["tabs"];
    let dock = &theme["app"]["presetDock"];
    let settings = &theme["app"]["settings"];
    let status = &theme["app"]["statusBar"];
    let terminal = &theme["terminal"];
    let effects_value = if document["effects"].is_object() {
        &document["effects"]
    } else {
        &theme["effects"]
    };
    let ansi = &terminal["ansiColors"];

    let terminal_background = color_string(terminal, &["background"], "#090c16");
    let terminal_foreground = color_string(terminal, &["foreground"], "#dce4f2");
    let canvas = color(shell, &["background"], &terminal_background);
    let panel = color(shell, &["backgroundSecondary", "panel"], "#101525");
    let text = color(shell, &["textMain", "foreground"], &terminal_foreground);
    let muted = color(shell, &["textDim"], "#7e8eaa");
    let accent = color(shell, &["accent"], "#38bdf8");

    let colors = AppColors {
        canvas,
        panel,
        raised: color(
            shell,
            &["buttonBackground"],
            &to_hex(color(
                tabs,
                &["idleBackground", "background"],
                &to_hex(panel),
            )),
        ),
        border: color(shell, &["border", "borderColor"], "#37486c"),
        text,
        muted,
        accent,
        accent_hover: color(shell, &["accentHover"], &to_hex(accent)),
        accent_alt: color(dock, &["accent", "widthAccent"], &to_hex(accent)),
        warning: color(status, &["warning", "highlight"], "#fbbf24"),
        tabs_background: color(tabs, &["background", "backgroundColor"], &to_hex(panel)),
        tabs_idle: color(
            tabs,
            &["idleBackground", "inactiveBackground"],
            &to_hex(panel),
        ),
        tabs_active: color(
            tabs,
            &["activeBackground", "activeBackgroundColor"],
            &to_hex(canvas),
        ),
        tabs_border: color(
            tabs,
            &["activeBorder", "activeBorderColor"],
            &to_hex(accent),
        ),
        dock_background: color(dock, &["background"], &to_hex(panel)),
        dock_button: color(
            dock,
            &["buttonBackground"],
            &to_hex(color(
                tabs,
                &["idleBackground", "background"],
                &to_hex(panel),
            )),
        ),
        dock_button_hover: color(
            dock,
            &["buttonHover"],
            &to_hex(color(shell, &["border", "borderColor"], "#37486c")),
        ),
        dock_button_text: color(dock, &["buttonText"], &to_hex(text)),
        settings_background: color(settings, &["background"], &to_hex(panel)),
        status_background: color(status, &["background", "backgroundColor"], &to_hex(panel)),
        status_text: color(status, &["text", "foreground"], &to_hex(muted)),
        status_border: color(status, &["border", "borderColor"], &to_hex(panel)),
    };

    let terminal_colors = TerminalColors {
        foreground: terminal_foreground,
        background: terminal_background,
        black: ansi_color(ansi, "black", "0", "#181818"),
        red: ansi_color(ansi, "red", "1", "#ac4242"),
        green: ansi_color(ansi, "green", "2", "#90a959"),
        yellow: ansi_color(ansi, "yellow", "3", "#f4bf75"),
        blue: ansi_color(ansi, "blue", "4", "#6a9fb5"),
        magenta: ansi_color(ansi, "magenta", "5", "#aa759f"),
        cyan: ansi_color(ansi, "cyan", "6", "#75b5aa"),
        white: ansi_color(ansi, "white", "7", "#d8d8d8"),
        bright_black: ansi_color(ansi, "brightBlack", "8", "#6b6b6b"),
        bright_red: ansi_color(ansi, "brightRed", "9", "#c55555"),
        bright_green: ansi_color(ansi, "brightGreen", "10", "#aac474"),
        bright_yellow: ansi_color(ansi, "brightYellow", "11", "#feca88"),
        bright_blue: ansi_color(ansi, "brightBlue", "12", "#82b8c8"),
        bright_magenta: ansi_color(ansi, "brightMagenta", "13", "#c28cb8"),
        bright_cyan: ansi_color(ansi, "brightCyan", "14", "#93d3c3"),
        bright_white: ansi_color(ansi, "brightWhite", "15", "#f8f8f8"),
    };

    let divider_document = &shell["paneDivider"];
    let divider = PaneDividerTheme {
        color: divider_document["color"]
            .as_str()
            .and_then(parse_color)
            .unwrap_or(colors.accent),
        thickness: divider_document["thickness"]
            .as_f64()
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(1.0, 6.0) as f32)
            .unwrap_or(2.0),
    };
    Ok(ThemeDefinition {
        id: string_at(&document["metadata"], "id")
            .unwrap_or(file_id)
            .to_owned(),
        name: string_at(&document["metadata"], "name")
            .unwrap_or(file_id)
            .to_owned(),
        description: string_at(&document["metadata"], "description")
            .unwrap_or("Bundled legacy ButtonsCLI theme")
            .to_owned(),
        source,
        native_version: document["metadata"]["nativeThemeVersion"]
            .as_u64()
            .filter(|version| *version > 0),
        colors,
        pane_divider: divider,
        terminal_colors,
        legacy_shader_requested: effects_value
            .get("shaderLabEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        effects: parse_effects(terminal, effects_value),
        typography: parse_typography(&theme["typography"], terminal),
        text_backing: TextBackingColors::from_value(&terminal["textBacking"]),
        edit_of: (source == ThemeSource::Personal)
            .then(|| document["metadata"]["editOf"].as_str().map(str::to_owned))
            .flatten(),
        topics: crate::theme_topics::of_document(
            &document["metadata"],
            string_at(&document["metadata"], "name").unwrap_or(file_id),
            string_at(&document["metadata"], "description").unwrap_or_default(),
        ),
        set: string_at(&document["metadata"], "set").map(str::to_owned),
        saved_at: ["updatedAt", "createdAt"]
            .iter()
            .find_map(|key| string_at(&document["metadata"], key))
            .map(str::to_owned),
    })
}

fn parse_effects(terminal: &Value, effects: &Value) -> TerminalEffects {
    let disabled = effects
        .get("masterDisabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let gradient_enabled = terminal
        .get("useGradient")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let gradient = gradient_enabled.then(|| {
        let mut colors: Vec<Color32> = terminal
            .get("gradientColors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(parse_color)
            .take(4)
            .collect();
        for key in [
            "gradientStart",
            "gradientEnd",
            "gradientColorC",
            "gradientColorD",
        ] {
            if colors.len() >= 4 {
                break;
            }
            if let Some(color) = string_at(terminal, key).and_then(parse_color) {
                colors.push(color);
            }
        }
        let background = string_at(terminal, "background")
            .and_then(parse_color)
            .unwrap_or(Color32::BLACK);
        while colors.len() < 4 {
            colors.push(background);
        }
        [colors[0], colors[1], colors[2], colors[3]]
    });

    let enabled =
        |key: &str| !disabled && effects.get(key).and_then(Value::as_bool).unwrap_or(false);
    let number = |key: &str, fallback: f32| {
        number_at(effects, key)
            .map(|value| value as f32)
            .unwrap_or(fallback)
    };
    let unit = |key: &str, fallback: f32| {
        let value = number(key, fallback);
        if value > 1.0 {
            value / 100.0
        } else {
            value
        }
    };
    let percent = |key: &str, fallback: f32| number(key, fallback) / 100.0;

    TerminalEffects {
        shader_background: ShaderBackground::from_value(&effects["shaderBackground"]),
        gradient,
        gradient_geometry: parse_gradient_geometry(terminal),
        gradient_animation: gradient_enabled
            && !disabled
            && terminal
                .get("gradientAnimation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        master_disabled: disabled,
        static_opacity: if enabled("staticEnabled") {
            unit("staticOpacity", unit("staticIntensity", 0.08)).clamp(0.0, 0.35)
        } else {
            0.0
        },
        static_density: unit("staticDensity", 0.2).clamp(0.02, 1.0),
        static_intensity: percent("staticIntensity", 50.0).clamp(0.0, 1.0),
        static_amplitude: percent("staticAmplitude", 50.0).clamp(0.0, 1.0),
        static_brightness: percent("staticBrightness", 42.0).clamp(0.0, 1.0),
        scanlines_strength: if enabled("scanlinesEnabled") {
            unit("scanlinesStrength", 0.08).clamp(0.0, 0.35)
        } else {
            0.0
        },
        scanlines_period: number("scanlinesPeriod", 4.0).clamp(2.0, 16.0),
        // Preserve the user's choice and parameters when the master switch is
        // off. The renderer applies the master gate at the point of use.
        row_banding_enabled: effects
            .get("rowBandingEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        row_banding_color: string_at(effects, "rowBandingColor")
            .and_then(parse_color)
            .unwrap_or(Color32::from_rgb(0, 255, 68)),
        row_banding_opacity: unit("rowBandingOpacity", 0.06).clamp(0.0, 0.35),
        // Preserve configured values across master-off; the effect runner
        // checks the master switch before drawing or scheduling frames.
        simple_noise_enabled: effects
            .get("simpleNoiseEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        simple_noise_amount: percent("simpleNoiseAmount", 24.0).clamp(0.0, 1.0),
        simple_noise_resolution: percent("simpleNoiseResolution", 50.0).clamp(0.08, 1.0),
        simple_noise_fps: number("simpleNoiseFps", 24.0).clamp(0.0, 60.0) as u32,
        simple_noise_min_brightness: percent("simpleNoiseMinBrightness", 32.0).clamp(0.0, 1.0),
        simple_noise_max_brightness: percent("simpleNoiseMaxBrightness", 68.0).clamp(0.0, 1.0),
        simple_noise_idle_enabled: effects
            .get("simpleNoiseIdleEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        simple_noise_idle_amount: percent("simpleNoiseIdleAmount", 50.0).clamp(0.0, 1.0),
        simple_noise_idle_delay_seconds: number("simpleNoiseIdleDelaySeconds", 60.0)
            .clamp(0.0, 3_600.0),
        simple_noise_idle_ramp_seconds: number("simpleNoiseIdleRampSeconds", 6.0).clamp(1.0, 300.0),
    }
}

fn parse_gradient_geometry(terminal: &Value) -> GradientGeometry {
    let kind = string_at(terminal, "gradientType")
        .or_else(|| string_at(terminal, "gradientDirection"))
        .unwrap_or("linear")
        .to_ascii_lowercase();
    let angle_degrees = number_at(terminal, "gradientAngle")
        .map(|value| value as f32)
        .unwrap_or(135.0)
        .rem_euclid(360.0);
    let center = parse_gradient_center(
        string_at(terminal, "gradientRadialPosition")
            .or_else(|| string_at(terminal, "gradientPosition"))
            .unwrap_or("center"),
    );
    let repeating = kind.starts_with("repeating-");
    if kind.contains("radial") && repeating {
        GradientGeometry::RepeatingRadial { center }
    } else if kind.contains("radial") {
        GradientGeometry::Radial { center }
    } else if kind.contains("conic") && repeating {
        GradientGeometry::RepeatingConic {
            center,
            angle_degrees,
        }
    } else if kind.contains("conic") {
        GradientGeometry::Conic {
            center,
            angle_degrees,
        }
    } else if repeating {
        GradientGeometry::RepeatingLinear { angle_degrees }
    } else {
        GradientGeometry::Linear { angle_degrees }
    }
}

fn parse_gradient_center(value: &str) -> [f32; 2] {
    let value = value.to_ascii_lowercase();
    let x = if value.contains("left") {
        0.0
    } else if value.contains("right") {
        1.0
    } else {
        0.5
    };
    let y = if value.contains("top") {
        0.0
    } else if value.contains("bottom") {
        1.0
    } else {
        0.5
    };
    [x, y]
}

fn parse_typography(value: &Value, terminal_theme: &Value) -> Option<Typography> {
    if !value.is_object()
        && ![
            "fontFamily",
            "fontSize",
            "fontWeight",
            "fontWeightBold",
            "drawBoldTextInBrightColors",
        ]
        .iter()
        .any(|key| terminal_theme.get(key).is_some())
    {
        return None;
    }
    let defaults = Typography::default();
    Some(Typography {
        shell: parse_zone(&value["shell"], defaults.shell, false),
        tabs: parse_zone(&value["tabs"], defaults.tabs, false),
        preset_dock: parse_zone(&value["presetDock"], defaults.preset_dock, false),
        settings: parse_zone(&value["settings"], defaults.settings, false),
        assistant: parse_zone(&value["assistant"], defaults.assistant, false),
        status_bar: parse_zone(&value["statusBar"], defaults.status_bar, false),
        terminal: parse_zone(
            terminal_theme,
            parse_zone(&value["terminal"], defaults.terminal, true),
            true,
        ),
        terminal_bold_weight: number_at(terminal_theme, "fontWeightBold")
            .unwrap_or(defaults.terminal_bold_weight as f64) as u16,
        draw_bold_bright: terminal_theme
            .get("drawBoldTextInBrightColors")
            .and_then(Value::as_bool)
            .unwrap_or(defaults.draw_bold_bright),
    })
}

fn parse_zone(value: &Value, mut fallback: FontZone, monospace_only: bool) -> FontZone {
    if let Some(family) = string_at(value, "fontFamily") {
        let family = normalize_family(family);
        fallback.family = if family.ends_with(" (System)") || family.ends_with(" (Custom)") {
            family
        } else {
            fonts::resolve_bundled_family(&family, monospace_only)
        };
    }
    if let Some(size) = number_at(value, "fontSize") {
        fallback.size = size as f32;
    }
    if let Some(weight) = number_at(value, "fontWeight") {
        fallback.weight = weight as u16;
    }
    if let Some(spacing) = number_at(value, "letterSpacing") {
        fallback.letter_spacing = spacing as f32;
    }
    fallback
}

fn normalize_family(stack: &str) -> String {
    let first = stack
        .split(',')
        .next()
        .unwrap_or(stack)
        .trim()
        .trim_matches(['\'', '"']);
    fonts::current_family_name(first).to_owned()
}

fn string_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

fn number_at(value: &Value, key: &str) -> Option<f64> {
    let value = value.get(key)?;
    value.as_f64().or_else(|| {
        value.as_str().and_then(|text| {
            text.trim()
                .trim_end_matches("px")
                .trim()
                .parse::<f64>()
                .ok()
        })
    })
}

fn color(value: &Value, keys: &[&str], fallback: &str) -> Color32 {
    parse_color(&color_string(value, keys, fallback)).unwrap_or(Color32::from_rgb(32, 32, 36))
}

fn color_string(value: &Value, keys: &[&str], fallback: &str) -> String {
    keys.iter()
        .find_map(|key| string_at(value, key))
        .filter(|color| parse_color(color).is_some())
        .unwrap_or(fallback)
        .to_owned()
}

fn ansi_color(ansi: &Value, named: &str, indexed: &str, fallback: &str) -> String {
    color_string(ansi, &[named, indexed], fallback)
}

pub(crate) fn parse_color(value: &str) -> Option<Color32> {
    let hex = value.strip_prefix('#')?;
    // Byte slicing below would panic inside a multi-byte character.
    if !hex.is_ascii() {
        return None;
    }
    match hex.len() {
        3 => Some(Color32::from_rgb(
            u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?,
            u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?,
            u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?,
        )),
        6 | 8 => Some(Color32::from_rgb(
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        )),
        _ => None,
    }
}

fn terminal_from_app(colors: &AppColors) -> TerminalColors {
    TerminalColors {
        foreground: to_hex(colors.text),
        background: to_hex(colors.canvas),
        black: to_hex(colors.raised),
        red: "#ff6b8a".into(),
        green: "#65d79b".into(),
        yellow: "#f5c36a".into(),
        blue: "#6da8ff".into(),
        magenta: "#c792ea".into(),
        cyan: "#55d9e5".into(),
        white: "#c9d4e7".into(),
        bright_black: "#697386".into(),
        bright_red: "#ff8da8".into(),
        bright_green: "#98e6b8".into(),
        bright_yellow: "#ffe29a".into(),
        bright_blue: "#9bc1ff".into(),
        bright_magenta: "#e1a6ff".into(),
        bright_cyan: "#8ceaf2".into(),
        bright_white: "#ffffff".into(),
    }
}

fn rgb(value: [u8; 3]) -> Color32 {
    Color32::from_rgb(value[0], value[1], value[2])
}

fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 * (1.0 - amount) + y as f32 * amount) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

pub(crate) fn to_hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

#[cfg(not(target_arch = "wasm32"))]
fn dim_hex(value: &str) -> String {
    parse_color(value)
        .map(|color| to_hex(mix(color, Color32::BLACK, 0.38)))
        .unwrap_or_else(|| "#404040".into())
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn colorful_shader_themes_load_with_working_shaders() {
        let catalog = super::ThemeCatalog::load();
        for id in [
            "shader-neon-arcade",
            "shader-midnight-synthwave",
            "shader-stained-glass",
            "shader-tropical-punch",
            "shader-galaxy-brain",
            "shader-vhs-rental-night",
            "shader-phosphor-static",
            "shader-candy-shop",
            "shader-northern-ribbons",
            "shader-disco-inferno",
        ] {
            let theme = catalog.get(id);
            assert_eq!(theme.id, id, "{id} is in the catalog");
            let shader = theme
                .effects
                .shader_background
                .as_ref()
                .unwrap_or_else(|| panic!("{id} carries a shader"));
            if let Some(custom) = &shader.custom {
                crate::plugins::effects::shader_expression::function(custom)
                    .unwrap_or_else(|error| panic!("{id}: {error}"));
            }
        }
    }

    #[test]
    fn browser_import_preserves_identity_and_rejects_invalid_documents() {
        let mut catalog = super::ThemeCatalog::load();
        let count = catalog.all().len();
        let mut document: serde_json::Value =
            serde_json::from_str(super::BUNDLED_THEME_JSON[0].1).unwrap();
        let id = catalog.import_browser_document(&document).unwrap();
        assert!(id.starts_with("browser:"));
        assert_eq!(catalog.all().len(), count + 1);
        document["metadata"]["name"] = serde_json::json!("Updated browser theme");
        assert_eq!(catalog.import_browser_document(&document).unwrap(), id);
        assert_eq!(catalog.all().len(), count + 1);
        assert_eq!(catalog.get(&id).name, "Updated browser theme");
        document["version"] = serde_json::json!(2);
        assert!(catalog.import_browser_document(&document).is_err());
        assert!(catalog
            .import_browser_document(&serde_json::json!({}))
            .is_err());
        assert_eq!(catalog.get(&id).name, "Updated browser theme");
    }

    use super::*;

    #[test]
    fn every_bundled_json_theme_loads() {
        let catalog = ThemeCatalog::load();
        assert_eq!(catalog.bundle_count(), BUNDLED_THEME_JSON.len());
        assert!(
            BUNDLED_THEME_JSON.len() >= 127,
            "retain the original bundle when adding themes"
        );
    }

    #[test]
    fn shader_background_contract_bounds_parameters_and_leaves_other_versions_inert() {
        let shader = ShaderBackground::from_value(
            &serde_json::json!({"version":1,"preset":"ink","strength":9,"speed":-5,"scale":99}),
        )
        .unwrap();
        assert_eq!(
            (shader.strength, shader.speed, shader.scale),
            (1.0, 0.0, 10.0)
        );
        assert!(
            ShaderBackground::from_value(&serde_json::json!({"version":2,"preset":"ink"}))
                .is_none()
        );
        assert!(ShaderBackground::from_value(
            &serde_json::json!({"preset":"arbitrary-source","source":"loop {}"})
        )
        .is_none());
        assert!(ShaderBackground::from_value(
            &serde_json::json!({"preset":"ink","strength":"NaN"})
        )
        .is_none());
        for family in ["My Mono (System)", "My UI (Custom)"] {
            let theme = parse_legacy_value(
                "fonts",
                &serde_json::json!({"theme":{"terminal":{"fontFamily":family}}}),
                ThemeSource::Personal,
            )
            .unwrap();
            assert_eq!(
                theme.typography.unwrap().terminal.family,
                family,
                "external face identity must survive import for runtime resolution"
            );
        }
    }

    #[test]
    fn personal_theme_document_can_define_pane_divider_style() {
        let document = serde_json::json!({"metadata":{"id":"divider","name":"Divider"},"theme":{"app":{"shell":{"paneDivider":{"color":"#123456","thickness":4.5}}}}});
        let theme = parse_legacy_value("divider", &document, ThemeSource::Personal).unwrap();
        assert_eq!(
            theme.pane_divider.color,
            Color32::from_rgb(0x12, 0x34, 0x56)
        );
        assert_eq!(theme.pane_divider.thickness, 4.5);
    }

    #[test]
    fn complete_legacy_catalog_is_present() {
        let catalog = ThemeCatalog::load();
        let legacy_code: Vec<Value> = serde_json::from_str(LEGACY_CODE_THEMES_JSON).unwrap();
        assert_eq!(legacy_code.len(), 428);
        assert_eq!(
            catalog.legacy_count(),
            BUNDLED_THEME_JSON.len() + legacy_code.len()
        );
        assert_eq!(
            catalog.all().len(),
            native_themes().len() + catalog.legacy_count()
        );
        assert_eq!(catalog.get("v4-zenburn").name, "v4-Zenburn");
    }

    #[test]
    fn legacy_percent_effects_and_string_typography_are_normalized() {
        let catalog = ThemeCatalog::load();
        let theme = catalog.get("1990crt");
        assert_eq!(theme.effects.static_opacity, 0.14);
        assert_eq!(theme.effects.static_density, 0.30);
        assert_eq!(theme.effects.scanlines_strength, 0.15);
        assert_eq!(theme.typography.as_ref().unwrap().terminal.weight, 400);
        assert_eq!(
            theme.typography.as_ref().unwrap().terminal.letter_spacing,
            0.2
        );
    }

    #[test]
    fn basic2_preserves_exact_terminal_palette() {
        let catalog = ThemeCatalog::load();
        let theme = catalog.get("basic2");
        assert_eq!(theme.terminal_colors.background, "#100f15");
        assert_eq!(theme.terminal_colors.red, "#cd3131");
        assert_eq!(theme.terminal_colors.bright_cyan, "#29b8db");
        assert!(theme.effects.gradient.is_some());
        let typography = theme.typography.as_ref().unwrap();
        assert_eq!(typography.terminal_bold_weight, 700);
        assert!(typography.draw_bold_bright);
    }

    #[test]
    fn legacy_gradient_geometry_is_preserved() {
        let catalog = ThemeCatalog::load();
        assert_eq!(
            catalog.get("neon_monster_mash").effects.gradient_geometry,
            GradientGeometry::Radial { center: [0.5, 0.5] }
        );
        assert_eq!(
            catalog.get("prismatic-stage").effects.gradient_geometry,
            GradientGeometry::Conic {
                center: [0.5, 0.5],
                angle_degrees: 90.0,
            }
        );
    }

    #[test]
    fn repeating_gradient_modes_and_master_disable_are_projected() {
        let modes = [
            (
                "repeating-linear",
                GradientGeometry::RepeatingLinear {
                    angle_degrees: 42.0,
                },
            ),
            (
                "repeating-radial",
                GradientGeometry::RepeatingRadial { center: [1.0, 0.0] },
            ),
            (
                "repeating-conic",
                GradientGeometry::RepeatingConic {
                    center: [1.0, 0.0],
                    angle_degrees: 42.0,
                },
            ),
        ];
        for (kind, expected) in modes {
            let document = serde_json::json!({
                "metadata": {"id": "repeat", "name": "Repeat"},
                "theme": {"terminal": {
                    "useGradient": true,
                    "gradientType": kind,
                    "gradientAngle": 42,
                    "gradientRadialPosition": "top-right",
                    "gradientAnimation": true,
                    "gradientColors": ["#ff0000", "#00ff00", "#0000ff", "#ffffff"]
                }},
                "effects": {
                    "masterDisabled": true,
                    "staticEnabled": true,
                    "scanlinesEnabled": true
                }
            });
            let theme = parse_legacy_value("repeat", &document, ThemeSource::Personal).unwrap();
            assert_eq!(theme.effects.gradient_geometry, expected, "{kind}");
            assert!(theme.effects.gradient.is_some(), "{kind}");
            assert!(!theme.effects.gradient_animation, "{kind}");
            assert_eq!(theme.effects.static_opacity, 0.0, "{kind}");
            assert_eq!(theme.effects.scanlines_strength, 0.0, "{kind}");
        }
    }

    #[test]
    fn row_banding_values_round_trip_and_master_disable_only_suppresses_rendering() {
        let document = serde_json::json!({
            "metadata": {"id": "bands", "name": "Bands"},
            "theme": {"terminal": {}},
            "effects": {
                "masterDisabled": true,
                "rowBandingEnabled": true,
                "rowBandingColor": "#123456",
                "rowBandingOpacity": 6
            }
        });
        let theme = parse_legacy_value("bands", &document, ThemeSource::Personal).unwrap();
        assert!(theme.effects.row_banding_enabled);
        assert_eq!(
            theme.effects.row_banding_color,
            Color32::from_rgb(0x12, 0x34, 0x56)
        );
        assert!((theme.effects.row_banding_opacity - 0.06).abs() < f32::EPSILON);
        assert!(crate::plugins::effects::row_banding::overlay_color(&theme.effects).is_none());
    }

    #[test]
    fn simple_noise_settings_preserve_legacy_percentages_and_master_off() {
        let document = serde_json::json!({
            "metadata": {"id": "noise", "name": "Noise"},
            "theme": {"terminal": {}},
            "effects": {
                "masterDisabled": true,
                "simpleNoiseEnabled": true,
                "simpleNoiseAmount": 24,
                "simpleNoiseResolution": 50,
                "simpleNoiseFps": 30,
                "simpleNoiseMinBrightness": 32,
                "simpleNoiseMaxBrightness": 68,
                "simpleNoiseIdleEnabled": true,
                "simpleNoiseIdleAmount": 50,
                "simpleNoiseIdleDelaySeconds": 45,
                "simpleNoiseIdleRampSeconds": 8
            }
        });
        let theme = parse_legacy_value("noise", &document, ThemeSource::Personal).unwrap();
        assert!(theme.effects.simple_noise_enabled);
        assert_eq!(theme.effects.simple_noise_amount, 0.24);
        assert_eq!(theme.effects.simple_noise_resolution, 0.5);
        assert_eq!(theme.effects.simple_noise_fps, 30);
        assert_eq!(theme.effects.simple_noise_min_brightness, 0.32);
        assert_eq!(theme.effects.simple_noise_max_brightness, 0.68);
        assert!(theme.effects.simple_noise_idle_enabled);
        assert_eq!(theme.effects.simple_noise_idle_amount, 0.5);
        assert_eq!(theme.effects.simple_noise_idle_delay_seconds, 45.0);
        assert_eq!(theme.effects.simple_noise_idle_ramp_seconds, 8.0);
        assert_eq!(
            crate::plugins::effects::simple_noise::frame_plan(&theme.effects, 1, 2)
                .repaint_after_ms,
            None
        );
    }

    #[test]
    fn disabled_gradient_does_not_request_animation() {
        let document = serde_json::json!({
            "metadata": {"id": "no-gradient", "name": "No gradient"},
            "theme": {"terminal": {
                "useGradient": false,
                "gradientAnimation": true
            }}
        });
        let theme = parse_legacy_value("no-gradient", &document, ThemeSource::Personal).unwrap();
        assert!(theme.effects.gradient.is_none());
        assert!(!theme.effects.gradient_animation);
    }

    #[test]
    fn legacy_shader_request_is_preserved_as_inert_metadata() {
        for requested in [false, true] {
            let document = serde_json::json!({
                "metadata": {"id": "shader", "name": "Shader"},
                "theme": {"terminal": {}},
                "effects": {"shaderLabEnabled": requested}
            });
            let theme = parse_legacy_value("shader", &document, ThemeSource::Personal).unwrap();
            assert_eq!(theme.legacy_shader_requested, requested);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn personal_themes_keep_colliding_ids_and_isolate_broken_files() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let profile = std::env::temp_dir().join(format!(
            "buttonscli-theme-test-{}-{nonce}",
            std::process::id()
        ));
        let themes = profile.join("themes");
        fs::create_dir_all(&themes).unwrap();
        let first =
            include_str!("../tests/fixtures/legacy/profiles/Work_Space/themes/duplicate-a.json")
                .replace("same-id", "basic2");
        let second =
            include_str!("../tests/fixtures/legacy/profiles/Work_Space/themes/duplicate-b.json");
        fs::write(themes.join("first.json"), first).unwrap();
        fs::write(themes.join("second.json"), second).unwrap();
        fs::write(themes.join("broken.json"), "{bad").unwrap();
        let mut catalog = ThemeCatalog::load();
        let base_count = catalog.all().len();
        let legacy_count = catalog.legacy_count();
        let warnings = catalog.load_personal("Work_Space", &profile);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("broken.json"));
        assert_eq!(catalog.legacy_count(), legacy_count);
        assert_eq!(catalog.all().len(), base_count + 2);
        assert_eq!(catalog.get("basic2").source, ThemeSource::LegacyBundle);
        assert_eq!(
            catalog.get("personal:Work_Space:first").source,
            ThemeSource::Personal
        );
        assert_ne!(
            catalog
                .get("personal:Work_Space:first")
                .terminal_colors
                .background,
            catalog
                .get("personal:Work_Space:second")
                .terminal_colors
                .background
        );
        assert_eq!(
            catalog
                .personal_document("personal:Work_Space:first")
                .unwrap()["metadata"]["id"],
            "basic2"
        );
        assert!(catalog
            .personal_document("personal:Work_Space:first")
            .unwrap()["effects"]["futureEffect"]
            .as_bool()
            .unwrap());
        let other_profile = profile.join("other");
        fs::create_dir(&other_profile).unwrap();
        assert!(catalog.load_personal("Other", &other_profile).is_empty());
        assert_eq!(catalog.all().len(), base_count);
        assert!(catalog
            .personal_document("personal:Work_Space:first")
            .is_none());
        fs::remove_dir_all(profile).unwrap();
    }
}
