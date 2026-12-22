//! Shaders and theme bundles that ship with the app. They live in
//! `assets/library/` and are chosen with Settings → Release picks; built-in
//! themes stay in `assets/themes/`.
use std::sync::OnceLock;

use crate::settings::ThemeBundle;
use crate::theme::SavedShader;

const SHADERS_JSON: &str = include_str!("../assets/library/shaders.json");
const BUNDLES_JSON: &str = include_str!("../assets/library/bundles.json");

/// Built-in shaders, listed after the user's saved ones in the Pattern picker.
pub(crate) fn shaders() -> &'static [SavedShader] {
    static SHADERS: OnceLock<Vec<SavedShader>> = OnceLock::new();
    SHADERS.get_or_init(|| parse(SHADERS_JSON, "shaders"))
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
        {
            let theme = crate::theme::parse_bundled_theme(id, json).unwrap();
            if let Some(custom) = theme.effects.shader_background.and_then(|s| s.custom) {
                crate::plugins::effects::shader_expression::program(&custom)
                    .unwrap_or_else(|error| panic!("{id}: {error}"));
            }
        }
    }

    /// The Everyday looks are the first thing people see: every label, button
    /// state and terminal color must read well in all of them.
    #[test]
    fn everyday_themes_keep_text_readable() {
        use crate::app::contrast_ratio;
        use crate::theme::{parse_bundled_theme, parse_color, BUNDLED_THEME_JSON};
        let mut seen = 0;
        for (id, json) in BUNDLED_THEME_JSON
            .iter()
            .filter(|(id, _)| id.starts_with("everyday-"))
        {
            seen += 1;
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
                let ratio = contrast_ratio(text, fill);
                assert!(ratio >= 4.5, "{id}: {what} is {ratio:.2}:1");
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
                        ratio >= 4.5,
                        "{id}: {hex} on {background:?} is {ratio:.2}:1"
                    );
                }
            }
        }
        assert_eq!(seen, 10);
    }
}
