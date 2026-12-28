//! Experimental: gradients, patterns and grain behind the left panel and the
//! bars. The options live only in `Preferences::panel_background`: themes and
//! bundles never read or write them, and off draws exactly what the theme
//! draws. Nothing here moves, so it never asks for a repaint.
//!
//! A pattern is one small tile, repeated by the GPU: each panel costs at most
//! three meshes whatever its size.

use super::*;
use crate::settings::{PanelBackground, PanelGradient, PanelPattern};
use egui::epaint::Vertex;

/// Text on a panel keeps at least this contrast, or three quarters of the
/// theme's own when that is lower: a theme with faint text still gets some.
const TEXT: (f32, f32) = (4.5, 0.75);
/// The same for the few words in an accent color.
const ACCENT: (f32, f32) = (2.5, 0.5);
/// Points; grain repeats after this many dots.
const GRAIN_TILE: usize = 128;
/// Samples per pixel side, for smooth pattern edges.
const SAMPLES: usize = 4;

/// Which switch in Settings → Experimental covers a panel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelArea {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Left,
    Bars,
}

/// Reserves the place right above the panel's own fill and below its
/// contents. `ButtonsApp::fill_panel_background` paints it once the panel's
/// final size is known.
pub(super) fn reserve(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.painter().add(egui::Shape::Noop)
}

fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let channel =
        |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}

/// How far all `layers` (a color and its share, bottom first) can be turned
/// up, 0 to 1, with every one of `texts` readable wherever they overlap. One
/// factor for all, so a strong gradient never hides the pattern.
fn readable_scale(
    fill: Color32,
    layers: &[(Color32, f32)],
    texts: &[(Color32, (f32, f32))],
) -> f32 {
    let steps = 40;
    (1..=steps)
        .rev()
        .map(|step| step as f32 / steps as f32)
        .find(|scale| {
            let mut fills = vec![fill];
            for (ink, amount) in layers {
                for index in 0..fills.len() {
                    fills.push(mix(fills[index], *ink, amount * scale));
                }
            }
            texts.iter().all(|(text, (minimum, share))| {
                let floor = minimum.min(contrast_ratio(*text, fill) * share);
                fills
                    .iter()
                    .all(|fill| contrast_ratio(*text, *fill) >= floor)
            })
        })
        .unwrap_or(0.0)
}

/// How much of the gradient color shows at (`u`, `v`), both 0 to 1.
fn gradient_at(gradient: PanelGradient, u: f32, v: f32) -> f32 {
    match gradient {
        PanelGradient::Off => 0.0,
        PanelGradient::Down => 1.0 - v,
        PanelGradient::Up => v,
        PanelGradient::Across => 1.0 - u,
        PanelGradient::Diagonal => 1.0 - (u + v) / 2.0,
        PanelGradient::Glow => {
            let distance = ((u - 0.5) * 1.6).hypot(v).min(1.0);
            (1.0 - distance * distance).powi(2)
        }
    }
}

fn gradient_mesh(
    rect: egui::Rect,
    gradient: PanelGradient,
    fill: Color32,
    color: Color32,
    amount: f32,
) -> egui::Mesh {
    // Straight gradients are exact with one cell; the glow needs a grid.
    let cells: u32 = if gradient == PanelGradient::Glow {
        16
    } else {
        1
    };
    let mut mesh = egui::Mesh::default();
    for row in 0..=cells {
        for column in 0..=cells {
            let (u, v) = (column as f32 / cells as f32, row as f32 / cells as f32);
            mesh.colored_vertex(
                rect.lerp_inside(egui::vec2(u, v)),
                mix(fill, color, amount * gradient_at(gradient, u, v)),
            );
        }
    }
    for row in 0..cells {
        for column in 0..cells {
            let first = row * (cells + 1) + column;
            let below = first + cells + 1;
            mesh.add_triangle(first, first + 1, below + 1);
            mesh.add_triangle(first, below + 1, below);
        }
    }
    mesh
}

/// Is there ink at (`x`, `y`), in tile units (0 to 1)? `line` is one screen
/// pixel in the same units.
fn has_ink(pattern: PanelPattern, x: f32, y: f32, line: f32) -> bool {
    // Distance to the nearest whole number.
    let near = |value: f32| (value - value.round()).abs();
    match pattern {
        PanelPattern::Off => false,
        PanelPattern::Dots => (x - 0.5).hypot(y - 0.5) < 0.16,
        PanelPattern::Grid => x < line || y < line,
        PanelPattern::Stripes => (x + y).fract() < 0.5,
        PanelPattern::Lattice => near(x + y).min(near(x - y)) < line * 0.7,
        PanelPattern::Checks => (x < 0.5) == (y < 0.5),
        PanelPattern::Waves => {
            let wave = 0.5 + 0.2 * (x * std::f32::consts::TAU).sin();
            (y - wave).abs() < line * 0.8
        }
    }
}

/// White ink on nothing; the mesh's vertex color tints it.
fn pattern_tile(pattern: PanelPattern, pixels: usize) -> egui::ColorImage {
    let grid = (pixels * SAMPLES) as f32;
    let line = 1.0 / pixels as f32;
    let mut image = egui::ColorImage::new([pixels, pixels], Color32::TRANSPARENT);
    for (index, pixel) in image.pixels.iter_mut().enumerate() {
        let (left, top) = (index % pixels * SAMPLES, index / pixels * SAMPLES);
        let inked = (0..SAMPLES * SAMPLES)
            .filter(|sample| {
                let x = (left + sample % SAMPLES) as f32 + 0.5;
                let y = (top + sample / SAMPLES) as f32 + 0.5;
                has_ink(pattern, x / grid, y / grid, line)
            })
            .count();
        *pixel = Color32::from_white_alpha((inked * 255 / (SAMPLES * SAMPLES)) as u8);
    }
    image
}

/// Light and dark specks, the same every time.
fn grain_tile() -> egui::ColorImage {
    let mut seed = 0x9e37_79b9_u32;
    let mut image = egui::ColorImage::new([GRAIN_TILE, GRAIN_TILE], Color32::TRANSPARENT);
    for pixel in &mut image.pixels {
        // xorshift32
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let level = (seed >> 24) as i32 - 128;
        let alpha = (level.unsigned_abs() * 2).min(255) as u8;
        *pixel = if level < 0 {
            Color32::from_black_alpha(alpha)
        } else {
            Color32::from_white_alpha(alpha)
        };
    }
    image
}

/// The texture in `slot`, built again only when `key` changes.
fn tile<K: Clone + PartialEq + Send + Sync + 'static>(
    ctx: &egui::Context,
    slot: &'static str,
    key: K,
    build: impl FnOnce() -> egui::ColorImage,
) -> egui::TextureHandle {
    let id = egui::Id::new(slot);
    if let Some((built_for, texture)) =
        ctx.data(|data| data.get_temp::<(K, egui::TextureHandle)>(id))
    {
        if built_for == key {
            return texture;
        }
    }
    let options = egui::TextureOptions {
        wrap_mode: egui::TextureWrapMode::Repeat,
        ..egui::TextureOptions::NEAREST
    };
    let texture = ctx.load_texture(slot, build(), options);
    ctx.data_mut(|data| data.insert_temp(id, (key, texture.clone())));
    texture
}

/// `texture` repeated over `rect`, `texel` screen pixels per texture pixel.
/// Tiles are lined up with the window, so neighboring panels match and every
/// texture pixel lands on whole screen pixels.
fn tiled_mesh(
    rect: egui::Rect,
    texture: &egui::TextureHandle,
    pixels_per_point: f32,
    texel: f32,
    tint: Color32,
) -> egui::Mesh {
    let scale = pixels_per_point / (texture.size()[0] as f32 * texel);
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for pos in [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ] {
        mesh.vertices.push(Vertex {
            pos,
            uv: (pos.to_vec2() * scale).to_pos2(),
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

/// Everything drawn over a panel's `fill`. Empty while there is nothing to
/// draw. `texts` lists the text colors used on the panel.
fn shapes(
    ctx: &egui::Context,
    options: &PanelBackground,
    colors: &AppColors,
    rect: egui::Rect,
    fill: Color32,
    texts: &[(Color32, (f32, f32))],
) -> Vec<egui::Shape> {
    let share = |on: bool, percent: u8, most: f32| {
        if on {
            f32::from(percent) / 100.0 * most
        } else {
            0.0
        }
    };
    let gradient = (
        crate::theme::parse_color(&options.gradient_color).unwrap_or(colors.accent),
        share(
            options.gradient != PanelGradient::Off,
            options.gradient_strength,
            0.8,
        ),
    );
    let pattern = (
        crate::theme::parse_color(&options.pattern_color).unwrap_or(colors.text),
        share(
            options.pattern != PanelPattern::Off,
            options.pattern_strength,
            0.6,
        ),
    );
    let grain = share(true, options.grain, 0.25);
    let layers = [
        gradient,
        pattern,
        (Color32::WHITE, grain),
        (Color32::BLACK, grain),
    ];
    let scale = readable_scale(fill, &layers, texts);

    let mut shapes = Vec::new();
    if gradient.1 > 0.0 {
        let amount = gradient.1 * scale;
        shapes.push(gradient_mesh(rect, options.gradient, fill, gradient.0, amount).into());
    }
    let pixels_per_point = ctx.pixels_per_point();
    if pattern.1 > 0.0 {
        // Even, so half-tile patterns stay sharp.
        let half = f32::from(options.pattern_size) * pixels_per_point / 2.0;
        let pixels = (half.round() as usize).clamp(2, 128) * 2;
        let texture = tile(
            ctx,
            "panel-background-pattern",
            (options.pattern, pixels),
            || pattern_tile(options.pattern, pixels),
        );
        let tint = pattern.0.to_opaque().gamma_multiply(pattern.1 * scale);
        shapes.push(tiled_mesh(rect, &texture, pixels_per_point, 1.0, tint).into());
    }
    if grain > 0.0 {
        let texture = tile(ctx, "panel-background-grain", (), grain_tile);
        let tint = Color32::WHITE.gamma_multiply(grain * scale);
        let texel = pixels_per_point.round().max(1.0);
        shapes.push(tiled_mesh(rect, &texture, pixels_per_point, texel, tint).into());
    }
    shapes
}

impl ButtonsApp {
    /// Fills the place `reserve` kept in the panel that gave `panel`. Does
    /// nothing while the experiment, or its switch for `area`, is off.
    /// `border` is the width of the frame's own outline, which stays visible.
    pub(super) fn fill_panel_background(
        &self,
        panel: &egui::Response,
        slot: Option<egui::layers::ShapeIdx>,
        area: PanelArea,
        fill: Color32,
        border: f32,
    ) {
        let options = &self.preferences.panel_background;
        let wanted = match area {
            PanelArea::Left => options.left_panel,
            PanelArea::Bars => options.bars,
        };
        let Some(slot) = slot.filter(|_| options.enabled && wanted) else {
            return;
        };
        let colors = self.colors();
        let mut texts = vec![(colors.text, TEXT)];
        match area {
            PanelArea::Left => texts.push((colors.accent_alt, ACCENT)),
            PanelArea::Bars => texts.push((colors.accent, ACCENT)),
        }
        if fill == colors.status_background {
            texts.push((colors.status_text, TEXT));
        }
        let rect = panel.rect.shrink(border);
        let shapes = shapes(&panel.ctx, options, &colors, rect, fill, &texts);
        panel
            .ctx
            .layer_painter(panel.layer_id)
            .with_clip_rect(rect)
            .set(slot, egui::Shape::Vec(shapes));
    }

    /// Settings → Experimental.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn panel_background_settings(&mut self, ui: &mut egui::Ui) {
        let locale = self.locale.clone();
        let text = |english: &'static str| crate::i18n::literal(&locale, english);
        let colors = self.colors();
        let options = &mut self.preferences.panel_background;
        let mut changed = false;
        ui.spaced_label(RichText::new(text("Panel backgrounds")).strong());
        changed |= ui
            .spaced_checkbox(
                &mut options.enabled,
                text("Gradients, patterns and grain on the panels"),
            )
            .on_hover_text(text("Drawn over the theme's own panel color. Themes and bundles are not changed and do not change this; turn it off to get the plain panels back."))
            .changed();
        if options.enabled {
            wrapping_row(ui, |ui| {
                changed |= ui
                    .spaced_checkbox(&mut options.left_panel, text("Left panel"))
                    .changed();
                changed |= ui
                    .spaced_checkbox(&mut options.bars, text("Top bars and status bar"))
                    .changed();
            });
            wrapping_row(ui, |ui| {
                ui.spaced_label(text("Gradient"));
                for (gradient, label) in [
                    (PanelGradient::Off, crate::i18n::key("Off")),
                    (PanelGradient::Down, crate::i18n::key("From the top")),
                    (PanelGradient::Up, crate::i18n::key("From the bottom")),
                    (PanelGradient::Across, crate::i18n::key("From the left")),
                    (PanelGradient::Diagonal, crate::i18n::key("Diagonal")),
                    (PanelGradient::Glow, crate::i18n::key("Glow")),
                ] {
                    changed |= ui
                        .selectable_value(
                            &mut options.gradient,
                            gradient,
                            crate::i18n::literal(&locale, label),
                        )
                        .changed();
                }
            });
            if options.gradient != PanelGradient::Off {
                changed |= color_row(
                    ui,
                    &locale,
                    "gradient",
                    &mut options.gradient_color,
                    colors.accent,
                );
                changed |= percent_slider(
                    ui,
                    &mut options.gradient_strength,
                    text("Gradient strength"),
                );
            }
            wrapping_row(ui, |ui| {
                ui.spaced_label(text("Pattern"));
                for (pattern, label) in [
                    (PanelPattern::Off, crate::i18n::key("Off")),
                    (PanelPattern::Dots, crate::i18n::key("Dots")),
                    (PanelPattern::Grid, crate::i18n::key("Grid")),
                    (PanelPattern::Stripes, crate::i18n::key("Stripes")),
                    (PanelPattern::Lattice, crate::i18n::key("Lattice")),
                    (PanelPattern::Checks, crate::i18n::key("Checks")),
                    (PanelPattern::Waves, crate::i18n::key("Waves")),
                ] {
                    changed |= ui
                        .selectable_value(
                            &mut options.pattern,
                            pattern,
                            crate::i18n::literal(&locale, label),
                        )
                        .changed();
                }
            });
            if options.pattern != PanelPattern::Off {
                changed |= color_row(
                    ui,
                    &locale,
                    "pattern",
                    &mut options.pattern_color,
                    colors.text,
                );
                changed |=
                    percent_slider(ui, &mut options.pattern_strength, text("Pattern strength"));
                let size = ui.add(
                    egui::Slider::new(&mut options.pattern_size, PanelBackground::PATTERN_SIZE)
                        .text(text("Pattern size")),
                );
                changed |= settled(&size);
            }
            changed |= percent_slider(ui, &mut options.grain, text("Grain"));
            if ui.small_button(text("Reset")).clicked() {
                *options = PanelBackground {
                    enabled: true,
                    ..Default::default()
                };
                changed = true;
            }
            ui.spaced_label(
                RichText::new(text(
                    "If the text would get hard to read, everything here is drawn weaker.",
                ))
                .small()
                .color(colors.muted),
            );
        }
        if changed {
            self.persist_native_preferences();
        }
    }
}

/// True once a slider change is finished: dragging must not save each step.
#[cfg(not(target_arch = "wasm32"))]
fn settled(response: &egui::Response) -> bool {
    response.drag_stopped() || (response.changed() && !response.dragged())
}

#[cfg(not(target_arch = "wasm32"))]
fn percent_slider(ui: &mut egui::Ui, value: &mut u8, label: String) -> bool {
    settled(&ui.add(egui::Slider::new(value, 0..=100).suffix("%").text(label)))
}

/// A color picker; an empty `hex` follows the theme's color `automatic`.
#[cfg(not(target_arch = "wasm32"))]
fn color_row(
    ui: &mut egui::Ui,
    locale: &str,
    id: &str,
    hex: &mut String,
    automatic: Color32,
) -> bool {
    let mut changed = false;
    ui.push_id(("panel-background-color", id), |ui| {
        wrapping_row(ui, |ui| {
            ui.spaced_label(crate::i18n::literal(locale, "Color"));
            let mut color = crate::theme::parse_color(hex).unwrap_or(automatic);
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                *hex = crate::theme::to_hex(color);
                changed = true;
            }
            if !hex.is_empty()
                && ui
                    .small_button(crate::i18n::literal(locale, "Use theme color"))
                    .clicked()
            {
                hex.clear();
                changed = true;
            }
        });
    });
    changed
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const RECT: egui::Rect = egui::Rect {
        min: egui::pos2(0.0, 0.0),
        max: egui::pos2(200.0, 600.0),
    };

    fn in_frame<R>(add: impl FnOnce(&egui::Context) -> R) -> R {
        let ctx = egui::Context::default();
        let mut add = Some(add);
        let mut result = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            if let Some(add) = add.take() {
                result = Some(add(ctx));
            }
        });
        result.unwrap()
    }

    #[test]
    fn defaults_are_a_soft_light_from_the_left_and_old_settings_still_load() {
        let default = Preferences::default().panel_background;
        assert!(default.enabled && default.left_panel && default.bars);
        assert_eq!(default.gradient, PanelGradient::Across);
        assert_eq!(default.pattern, PanelPattern::Off);
        assert_eq!((default.gradient_strength, default.grain), (25, 15));
        // Someone who turned it off keeps it off.
        let off: Preferences =
            serde_json::from_str(r#"{"panel_background": {"enabled": false}}"#).unwrap();
        assert!(!off.panel_background.enabled);
        let old: Preferences = serde_json::from_str(r#"{"calm_mode": true}"#).unwrap();
        assert_eq!(old.panel_background, PanelBackground::default());
        let mut wild: Preferences =
            serde_json::from_str(r#"{"panel_background": {"grain": 255, "pattern_size": 0}}"#)
                .unwrap();
        wild.panel_background.normalize();
        assert_eq!(wild.panel_background.grain, 100);
        assert_eq!(
            wild.panel_background.pattern_size,
            *PanelBackground::PATTERN_SIZE.start()
        );
    }

    #[test]
    fn text_stays_readable_and_every_layer_shows_in_every_theme() {
        let themes = ThemeCatalog::load();
        assert!(!themes.all().is_empty());
        for theme in themes.all() {
            let colors = &theme.colors;
            for fill in [
                colors.panel,
                colors.dock_background,
                colors.status_background,
            ] {
                for ink in [colors.accent, Color32::WHITE, Color32::BLACK] {
                    let layers = [(ink, 0.8), (colors.text, 0.6)];
                    let scale = readable_scale(fill, &layers, &[(colors.text, TEXT)]);
                    let own = contrast_ratio(colors.text, fill);
                    let covered = mix(mix(fill, ink, 0.8 * scale), colors.text, 0.6 * scale);
                    let shown = contrast_ratio(colors.text, covered);
                    assert!(shown >= own.min(4.5) * 0.74, "{}: {shown}", theme.name);
                    assert!(scale > 0.0, "{}: nothing is drawn", theme.name);
                }
            }
        }
    }

    #[test]
    fn every_pattern_draws_something_but_leaves_panel_showing() {
        for pattern in [
            PanelPattern::Dots,
            PanelPattern::Grid,
            PanelPattern::Stripes,
            PanelPattern::Lattice,
            PanelPattern::Checks,
            PanelPattern::Waves,
        ] {
            for pixels in [4, 16, 64] {
                let tile = pattern_tile(pattern, pixels);
                let ink: usize = tile.pixels.iter().map(|pixel| usize::from(pixel.a())).sum();
                let share = ink as f32 / (255 * pixels * pixels) as f32;
                assert!(share > 0.02 && share < 0.8, "{pattern:?} {pixels}: {share}");
            }
        }
    }

    #[test]
    fn each_part_is_one_mesh_and_nothing_is_drawn_when_all_are_off() {
        let colors = ThemeCatalog::load().all()[0].colors.clone();
        let count = |options: &PanelBackground| {
            in_frame(|ctx| {
                shapes(
                    ctx,
                    options,
                    &colors,
                    RECT,
                    colors.panel,
                    &[(colors.text, TEXT)],
                )
                .len()
            })
        };
        let mut options = PanelBackground {
            pattern: PanelPattern::Dots,
            ..Default::default()
        };
        assert_eq!(count(&options), 3);
        options.grain = 0;
        assert_eq!(count(&options), 2);
        options.pattern = PanelPattern::Off;
        assert_eq!(count(&options), 1);
        options.gradient = PanelGradient::Off;
        assert_eq!(count(&options), 0);
    }

    #[test]
    fn a_tile_is_built_again_only_when_its_key_changes() {
        in_frame(|ctx| {
            let get = |pixels| {
                tile(ctx, "test-tile", pixels, || {
                    pattern_tile(PanelPattern::Dots, pixels)
                })
                .id()
            };
            let first = get(8);
            assert_eq!(first, get(8));
            assert_ne!(first, get(10));
        });
    }
}
