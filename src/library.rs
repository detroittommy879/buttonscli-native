//! Shaders and theme bundles that ship with the app. They live in
//! `assets/library/` and are chosen with Settings → Release picks; built-in
//! themes stay in `assets/themes/`. The shaders of shipped theme sets
//! (`metadata.set`) are read from those themes, never stored twice.
use std::sync::OnceLock;

use crate::settings::ThemeBundle;
use crate::theme::SavedShader;
use crate::theme_topics::Topic;

const SHADERS_JSON: &str = include_str!("../assets/library/shaders.json");
const BUNDLES_JSON: &str = include_str!("../assets/library/bundles.json");

/// Built-in shaders, listed after the user's saved ones in the Pattern picker:
/// the theme sets' (newest) first.
pub(crate) fn shaders() -> &'static [SavedShader] {
    static SHADERS: OnceLock<Vec<SavedShader>> = OnceLock::new();
    SHADERS.get_or_init(|| {
        let mut shaders: Vec<_> = set_shaders().iter().map(|set| set.shader.clone()).collect();
        shaders.extend(parse(SHADERS_JSON, "shaders"));
        shaders
    })
}

/// A shader that comes from a theme of a shipped set.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct SetShader {
    shader: SavedShader,
    set: String,
    topics: Vec<Topic>,
}

fn set_shaders() -> &'static [SetShader] {
    static SHADERS: OnceLock<Vec<SetShader>> = OnceLock::new();
    SHADERS.get_or_init(|| {
        let mut found: Vec<(Option<String>, SetShader)> = crate::theme::BUNDLED_THEME_JSON
            .iter()
            // Parsing all 800 files again would be slow; few name a set.
            .filter(|(_, json)| json.contains("\"set\":"))
            .filter_map(|(id, json)| crate::theme::parse_bundled_theme(id, json).ok())
            .filter_map(|theme| {
                let background = theme.effects.shader_background?;
                let shader = SavedShader {
                    shader: background.custom?,
                    colors: background.colors,
                };
                let (set, topics) = (theme.set?, theme.topics);
                Some((
                    theme.saved_at,
                    SetShader {
                        shader,
                        set,
                        topics,
                    },
                ))
            })
            .collect();
        // Newest set first, then by name.
        found.sort_by(|(a_time, a), (b_time, b)| {
            b_time
                .cmp(a_time)
                .then_with(|| a.shader.shader.name.cmp(&b.shader.shader.name))
        });
        found.into_iter().map(|(_, shader)| shader).collect()
    })
}

/// What a shader is about, and the shipped set it belongs to. The user's own
/// shaders go by their name.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn shader_topics(
    shader: &crate::theme::CustomShader,
) -> (Vec<Topic>, Option<&'static str>) {
    set_shaders()
        .iter()
        .find(|set| set.shader.shader.same_as(shader))
        .map_or_else(
            || (crate::theme_topics::from_text(&shader.name, ""), None),
            |set| (set.topics.clone(), Some(set.set.as_str())),
        )
}

/// Built-in theme bundles, listed after the user's own.
pub(crate) fn bundles() -> &'static [ThemeBundle] {
    static BUNDLES: OnceLock<Vec<ThemeBundle>> = OnceLock::new();
    BUNDLES.get_or_init(|| parse(BUNDLES_JSON, "bundles"))
}

fn parse<T: serde::de::DeserializeOwned>(json: &str, what: &str) -> Vec<T> {
    serde_json::from_str(json).unwrap_or_else(|error| {
        log::warn!("built-in {what} are invalid: {error}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires owned web export; set BUTTONSCLI_WEB_LIBRARY_EXPORT"]
    fn exported_personal_web_shaders_compile() {
        let path = std::env::var_os("BUTTONSCLI_WEB_LIBRARY_EXPORT").expect("owned export path");
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let shaders: Vec<crate::theme::SavedShader> =
            serde_json::from_value(data["shaders"].clone()).unwrap();
        assert!(!shaders.is_empty());
        for item in &shaders {
            crate::plugins::effects::shader_expression::program(&item.shader)
                .unwrap_or_else(|error| panic!("{}: {error}", item.shader.name));
        }
        println!("Validated {} exported personal shaders", shaders.len());
    }

    #[test]
    fn built_in_library_parses_and_every_shader_compiles() {
        // A syntactically valid JSON document can still fail typed deserialization.
        // Do not let the runtime's empty-list fallback hide broken shipped assets.
        let shaders: Vec<crate::theme::SavedShader> =
            serde_json::from_str(super::SHADERS_JSON).unwrap();
        let bundles: Vec<crate::settings::ThemeBundle> =
            serde_json::from_str(super::BUNDLES_JSON).unwrap();
        assert!(!shaders.is_empty() && !bundles.is_empty());
        for item in super::shaders() {
            crate::plugins::effects::shader_expression::function(&item.shader)
                .unwrap_or_else(|error| panic!("{}: {error}", item.shader.name));
        }
        let catalog = crate::theme::ThemeCatalog::load();
        for bundle in &bundles {
            assert!(bundle.panes.len() <= crate::settings::MAX_PANE_LOOKS);
            for id in [
                &bundle.theme_id,
                &bundle.app_theme_id,
                &bundle.terminal_theme_id,
                &bundle.gradient_theme_id,
                &bundle.effects_theme_id,
            ]
            .into_iter()
            .chain(
                bundle
                    .panes
                    .iter()
                    .filter_map(|pane| pane.theme_id.as_ref()),
            )
            .filter(|id| !id.is_empty())
            {
                assert!(
                    catalog.all().iter().any(|theme| &theme.id == id),
                    "{} references missing theme {id}",
                    bundle.name
                );
            }
        }
        // Some imported bodies predate the current dialect. Validate every
        // new Pane Focus body, including the copy embedded in each theme.
        for (id, json) in crate::theme::BUNDLED_THEME_JSON
            .iter()
            .filter(|(id, _)| id.starts_with("pane-focus-") || id.starts_with("everyday-"))
            .chain(set_themes())
        {
            let theme = crate::theme::parse_bundled_theme(id, json).unwrap();
            if let Some(custom) = theme.effects.shader_background.and_then(|s| s.custom) {
                crate::plugins::effects::shader_expression::program(&custom)
                    .unwrap_or_else(|error| panic!("{id}: {error}"));
            }
        }
    }

    /// Theme files of the shipped sets (`scripts/import-theme-set.py`).
    fn set_themes() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
        crate::theme::BUNDLED_THEME_JSON
            .iter()
            .filter(|(_, json)| json.contains("\"set\":"))
    }

    #[test]
    fn theme_sets_bring_their_shaders_topics_and_bundles() {
        let count = set_themes().count();
        assert!(count >= 176);
        // Listed once each, before the older shaders.
        let shaders = &super::shaders()[..count];
        for saved in shaders {
            let (topics, set) = super::shader_topics(&saved.shader);
            assert!(set.is_some() && !topics.is_empty(), "{}", saved.shader.name);
            assert!(saved.colors.is_some(), "{}", saved.shader.name);
        }
        let ids: std::collections::BTreeSet<_> = shaders.iter().map(|s| &s.shader.id).collect();
        assert_eq!(ids.len(), count);
        assert!(super::bundles()
            .iter()
            .any(|b| b.name == "Quiet Hours / Rain"));
        let own = crate::theme::CustomShader {
            name: "My snow".into(),
            ..Default::default()
        };
        assert_eq!(
            super::shader_topics(&own).0,
            [crate::theme_topics::Topic::Snow]
        );
    }

    /// The Everyday looks are the first thing people see: every label, button
    /// state and terminal color must read well in all of them, and in the sets.
    #[test]
    fn everyday_themes_keep_text_readable() {
        use crate::app::contrast_ratio;
        use crate::theme::{parse_bundled_theme, parse_color, BUNDLED_THEME_JSON};
        let mut seen = 0;
        for (id, json) in BUNDLED_THEME_JSON
            .iter()
            .filter(|(id, json)| id.starts_with("everyday-") || json.contains("\"set\":"))
        {
            // Set themes may be a hair lower where a gradient is brightest.
            let everyday = id.starts_with("everyday-");
            let least = if everyday { 4.5 } else { 4.2 };
            seen += usize::from(everyday);
            let theme = parse_bundled_theme(id, json).unwrap();
            assert_eq!(&theme.id, id);
            let c = &theme.colors;
            for (what, text, fill) in [
                ("text on panels", c.text, c.panel),
                ("text on the window", c.text, c.canvas),
                ("text on buttons", c.text, c.raised),
                ("text on hovered buttons", c.text, c.accent_hover),
                ("text in settings", c.text, c.settings_background),
                ("dim text", c.muted, c.panel),
                ("left button text", c.dock_button_text, c.dock_button),
                (
                    "hovered left button",
                    c.dock_button_text,
                    c.dock_button_hover,
                ),
                ("status text", c.status_text, c.status_background),
                ("accent on the status bar", c.accent, c.status_background),
                ("warning on the status bar", c.warning, c.status_background),
                ("left panel title", c.accent_alt, c.dock_background),
            ] {
                // The app picks a readable color for hovered buttons itself.
                if !everyday && what == "text on hovered buttons" {
                    continue;
                }
                let ratio = contrast_ratio(text, fill);
                assert!(ratio >= least, "{id}: {what} is {ratio:.2}:1");
            }
            // The gradient shows when shaders are off or there is no GPU.
            let terminal = &theme.terminal_colors;
            let mut backgrounds = vec![parse_color(&terminal.background).unwrap()];
            backgrounds.extend(theme.effects.gradient.into_iter().flatten());
            for hex in [
                &terminal.red,
                &terminal.green,
                &terminal.yellow,
                &terminal.blue,
                &terminal.magenta,
                &terminal.cyan,
                &terminal.white,
                &terminal.bright_black,
                &terminal.bright_red,
                &terminal.bright_green,
                &terminal.bright_yellow,
                &terminal.bright_blue,
                &terminal.bright_magenta,
                &terminal.bright_cyan,
                &terminal.bright_white,
                &terminal.foreground,
            ] {
                for background in &backgrounds {
                    let ratio = contrast_ratio(parse_color(hex).unwrap(), *background);
                    assert!(
                        ratio >= least,
                        "{id}: {hex} on {background:?} is {ratio:.2}:1"
                    );
                }
            }
        }
        assert_eq!(seen, 10);
    }
}
