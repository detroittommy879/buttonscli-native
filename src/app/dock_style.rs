//! Left panel layout and per-button looks: separator lines, gaps, full-width
//! buttons, and color offsets (`ButtonTint`) applied on top of whatever the
//! theme's dock colors are, so a button can be a bit darker, brighter, more
//! contrasting or another hue without making a new theme. The tint lives on
//! the preset itself (its only owner); the theme still owns the base colors.

use super::*;
use crate::settings::{ButtonTint, PresetKind};
use egui::ecolor::Hsva;

/// `color` moved by `tint` (hue, saturation, brightness; contrast is for text).
pub(super) fn tint_color(color: Color32, tint: ButtonTint) -> Color32 {
    if tint.is_plain() {
        return color;
    }
    let tint = tint.clamped();
    let mut hsva = Hsva::from(color);
    if tint.hue != 0 {
        hsva.h = (hsva.h + f32::from(tint.hue) / 360.0).rem_euclid(1.0);
        // Grey and near-black have no visible hue to turn: lift them to a
        // light, visible tint of the new color.
        hsva.s = hsva.s.max(0.35);
        hsva.v = hsva.v.max(0.2);
    }
    hsva.s = toward(hsva.s, f32::from(tint.saturation) / 100.0);
    hsva.v = toward(hsva.v, f32::from(tint.brightness) / 100.0);
    Color32::from(hsva)
}

/// `value` (0..1) moved `amount` (-1..1) of the way to 1 or to 0.
fn toward(value: f32, amount: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if amount >= 0.0 {
        value + (1.0 - value) * amount.min(1.0)
    } else {
        value * (1.0 + amount.max(-1.0))
    }
}

/// Text color pushed away from (positive) or toward (negative) `fill`.
/// Never all the way: at -100 the text keeps 30% of its difference.
pub(super) fn contrast_text(text: Color32, fill: Color32, contrast: i8) -> Color32 {
    if contrast == 0 {
        return text;
    }
    let amount = f32::from(contrast.clamp(-100, 100)) / 100.0;
    let scale = if amount >= 0.0 {
        1.0 + amount * 1.5
    } else {
        1.0 + amount * 0.7
    };
    let channel = |text: u8, fill: u8| {
        let (text, fill) = (f32::from(text), f32::from(fill));
        (fill + (text - fill) * scale).round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        channel(text.r(), fill.r()),
        channel(text.g(), fill.g()),
        channel(text.b(), fill.b()),
        text.a(),
    )
}

/// Runs `add` with the button colors tinted, then puts them back. Not a
/// `ui.scope`: a child `Ui` would break the dock's wrapping rows.
pub(super) fn with_tint<R>(
    ui: &mut egui::Ui,
    tint: ButtonTint,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if tint.is_plain() {
        return add(ui);
    }
    let saved = ui.visuals().clone();
    {
        let visuals = ui.visuals_mut();
        let base_text = visuals.override_text_color;
        let fill = tint_color(visuals.widgets.inactive.weak_bg_fill, tint);
        for widget in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            widget.bg_fill = tint_color(widget.bg_fill, tint);
            widget.weak_bg_fill = tint_color(widget.weak_bg_fill, tint);
            widget.fg_stroke.color =
                contrast_text(widget.fg_stroke.color, widget.weak_bg_fill, tint.contrast);
        }
        visuals.override_text_color =
            base_text.map(|text| contrast_text(text, fill, tint.contrast));
    }
    let result = add(ui);
    *ui.visuals_mut() = saved;
    result
}

/// One separator or gap entry. Clickable only for its right-click menu.
pub(super) fn dock_divider(
    ui: &mut egui::Ui,
    preset: &CommandPreset,
    colors: &AppColors,
) -> egui::Response {
    let width = ui.available_width().max(1.0);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = (preset.kind == PresetKind::Separator && !preset.label.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(preset.label.clone(), font, colors.muted)
    });
    let height = galley.as_ref().map_or(14.0, |galley| galley.size().y + 8.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let painter = ui.painter();
    let y = rect.center().y;
    let line = Stroke::new(1.0_f32, colors.accent_alt.gamma_multiply(0.7));
    match (preset.kind, galley) {
        (PresetKind::Separator, Some(galley)) => {
            let text_x = rect.left() + 10.0;
            painter.hline(rect.left()..=text_x - 4.0, y, line);
            let text_right = text_x + galley.size().x;
            painter.galley(
                egui::pos2(text_x, y - galley.size().y / 2.0),
                galley,
                colors.muted,
            );
            if text_right + 4.0 < rect.right() {
                painter.hline(text_right + 4.0..=rect.right(), y, line);
            }
        }
        (PresetKind::Separator, None) => {
            painter.hline(rect.x_range(), y, line);
        }
        _ => {}
    }
    if response.hovered() {
        painter.rect_stroke(
            rect,
            3.0,
            Stroke::new(1.0_f32, colors.muted.gamma_multiply(0.5)),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// Where a dock entry goes in the compact (wrapping) dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    /// Joins the current wrapping row.
    InRow,
    /// Ends the current row and takes a row of its own.
    OwnRow,
}

pub(super) fn placement(preset: &CommandPreset) -> Placement {
    if preset.is_command() && !preset.wide {
        Placement::InRow
    } else {
        Placement::OwnRow
    }
}

/// Consecutive in-row entries grouped, every own-row entry alone, in order.
pub(super) fn compact_groups(presets: &[CommandPreset]) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut start = 0;
    for (index, preset) in presets.iter().enumerate() {
        if placement(preset) == Placement::OwnRow {
            if start < index {
                groups.push(start..index);
            }
            groups.push(index..index + 1);
            start = index + 1;
        }
    }
    if start < presets.len() {
        groups.push(start..presets.len());
    }
    groups
}

/// Packs buttons of these natural widths into rows of `available`, `gap`
/// apart. Each row fills the panel: equal columns where every label fits
/// one, so rows share the same edges, else the spare width split evenly.
fn dock_rows(widths: &[f32], available: f32, gap: f32) -> Vec<Vec<f32>> {
    let mut rows: Vec<Vec<f32>> = Vec::new();
    let mut used = 0.0;
    for &width in widths {
        let width = width.min(available);
        match rows.last_mut() {
            Some(row) if used + gap + width <= available => {
                row.push(width);
                used += gap + width;
            }
            _ => {
                rows.push(vec![width]);
                used = width;
            }
        }
    }
    for row in &mut rows {
        let room = available - gap * (row.len() - 1) as f32;
        let column = (room / row.len() as f32).floor();
        if row.iter().all(|&width| width <= column) {
            row.fill(column);
        } else {
            let extra = (room - row.iter().sum::<f32>()) / row.len() as f32;
            for width in row.iter_mut() {
                *width += extra.floor();
            }
        }
        // Whole points keep outlines crisp; the last button takes the rest,
        // so every row ends on the same edge.
        let rest = room - row.iter().sum::<f32>();
        if let Some(last) = row.last_mut() {
            *last += rest;
        }
    }
    rows
}

/// Horizontal padding of left-panel buttons: less than elsewhere, so two
/// short commands fit side by side in a narrow panel.
const DOCK_PADDING: f32 = 8.0;
/// Least height of a button that has a row to itself.
const DOCK_ROW_HEIGHT: f32 = 30.0;

/// Width of the "⋮" button beside a command, with the gap before it.
fn actions_width(ui: &egui::Ui) -> f32 {
    label_size(ui, "⋮").x + 2.0 * DOCK_PADDING + ui.spacing().item_spacing.x
}

/// The size of a whole button label on one line.
fn label_size(ui: &egui::Ui, label: &str) -> egui::Vec2 {
    crate::ui_text::spaced_text(ui, label)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        )
        .size()
}

/// One row of the left panel. Its height is fixed before anything is drawn:
/// `ui.horizontal` centers on a line that grows with each taller button, which
/// put every button a few points lower than the one before it.
fn dock_row<R>(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().interact_size.y = height;
        ui.spacing_mut().button_padding.x = DOCK_PADDING;
        add(ui)
    })
    .inner
}

/// Lays these labels out as rows of left-panel buttons. `extra` is the width
/// of whatever `add` puts beside each button; `add` gets the button's size.
/// Rows are at least `min_height` tall. Labels wider than the panel are cut.
pub(super) fn dock_button_rows(
    ui: &mut egui::Ui,
    labels: &[&str],
    extra: f32,
    min_height: f32,
    mut add: impl FnMut(&mut egui::Ui, usize, egui::Vec2),
) {
    let available = ui.available_width();
    let sizes: Vec<_> = labels.iter().map(|label| label_size(ui, label)).collect();
    let widths: Vec<f32> = sizes
        .iter()
        // A point to spare, so rounding never cuts a label that fits.
        .map(|size| (size.x + 2.0 * DOCK_PADDING + extra + 1.0).ceil())
        .collect();
    let mut index = 0;
    for row in dock_rows(&widths, available, ui.spacing().item_spacing.x) {
        let height = sizes[index..index + row.len()]
            .iter()
            .fold(0.0_f32, |height, size| height.max(size.y));
        let height = (height + 2.0 * ui.spacing().button_padding.y)
            .ceil()
            .max(min_height);
        dock_row(ui, height, |ui| {
            for width in row {
                add(ui, index, egui::vec2((width - extra).max(1.0), height));
                index += 1;
            }
        });
    }
}

/// `color` moved toward white (positive) or black, keeping its opacity.
fn shade(color: Color32, amount: f32) -> Color32 {
    let target = if amount > 0.0 { 255.0 } else { 0.0 };
    let channel =
        |value: u8| (f32::from(value) + (target - f32::from(value)) * amount.abs()).round() as u8;
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(channel(r), channel(g), channel(b), a)
}

/// A rounded rectangle shaded evenly from `top` to `bottom`.
fn shaded_rect(rect: egui::Rect, radius: f32, top: Color32, bottom: Color32) -> egui::Mesh {
    use std::f32::consts::FRAC_PI_2;
    const STEPS: usize = 6;
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut mesh = egui::Mesh::default();
    let mut vertex = |position: egui::Pos2| {
        let along = ((position.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        mesh.colored_vertex(position, top.lerp_to_gamma(bottom, along));
    };
    vertex(rect.center());
    let inner = rect.shrink(radius);
    let corners = [
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
        inner.right_top(),
    ];
    for (quarter, corner) in corners.into_iter().enumerate() {
        for step in 0..=STEPS {
            let angle = (quarter as f32 + step as f32 / STEPS as f32) * FRAC_PI_2;
            vertex(corner + radius * egui::Vec2::angled(angle));
        }
    }
    let count = mesh.vertices.len() as u32 - 1;
    for point in 0..count {
        mesh.add_triangle(0, 1 + point, 1 + (point + 1) % count);
    }
    mesh
}

/// A left-panel button: the theme's button colors with a faint top light and
/// a small soft shadow, so it reads as something to press. Pressing it takes
/// the shadow away and turns the light around. A label that does not fit ends
/// in "…" and shows whole on hover. It must never make the button wider: egui
/// then widens the panel, and everything below is cut off at its edge.
pub(super) fn dock_button(ui: &mut egui::Ui, size: egui::Vec2, label: &str) -> egui::Response {
    let face = ui.painter().add(egui::Shape::Noop);
    let room = size.x - 2.0 * ui.spacing().button_padding.x;
    let cut = label_size(ui, label).x > room;
    let button = crate::ui_text::button(ui, label)
        .truncate()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE);
    let mut response = ui.add_sized(size, button);
    if cut {
        response = response.on_hover_text(label);
    }
    if !ui.is_rect_visible(response.rect) {
        return response;
    }
    let pressed = response.is_pointer_button_down_on();
    // A press keeps the hover colors: the label color is fixed, and may not
    // be readable on the accent that egui fills pressed buttons with.
    let visuals = if pressed {
        &ui.visuals().widgets.hovered
    } else {
        ui.style().interact(&response)
    };
    let fill = visuals.weak_bg_fill;
    let light = relative_luminance(fill) > 0.179;
    let (top, bottom) = match (pressed, light) {
        (true, _) => (shade(fill, -0.10), fill),
        (false, true) => (shade(fill, 0.35), shade(fill, -0.04)),
        (false, false) => (shade(fill, 0.07), shade(fill, -0.10)),
    };
    let rect = response.rect;
    let mut shapes = Vec::with_capacity(3);
    // A shadow would show through a see-through button.
    if !pressed && fill.is_opaque() {
        let shadow = egui::Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: Color32::from_black_alpha(if light { 45 } else { 110 }),
        };
        shapes.push(shadow.as_shape(rect, visuals.corner_radius).into());
    }
    let radius = f32::from(visuals.corner_radius.nw);
    shapes.push(egui::Shape::mesh(shaded_rect(
        // Inside the outline, which smooths the edge.
        rect.shrink(0.5),
        (radius - 0.5).max(0.0),
        top,
        bottom,
    )));
    shapes.push(egui::Shape::rect_stroke(
        rect,
        visuals.corner_radius,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    ));
    ui.painter().set(face, egui::Shape::Vec(shapes));
    response
}

/// A left-panel button as wide as the panel.
pub(super) fn dock_wide_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let size = egui::vec2(ui.available_width(), DOCK_ROW_HEIGHT);
    dock_button(ui, size, label)
}

/// The theme's button colors for everything in the left panel.
pub(super) fn dock_visuals(ui: &mut egui::Ui, colors: &AppColors) {
    // Many themes give these buttons almost the panel's own color.
    let fill = separated(colors.dock_button, colors.dock_background, 1.15);
    let hovered = separated(colors.dock_button_hover, fill, 1.15);
    let outline = separated(colors.border, fill, 1.35);
    // The same small gap between buttons and between rows.
    ui.spacing_mut().item_spacing = Vec2::splat(7.0);
    let visuals = ui.visuals_mut();
    let widgets = &mut visuals.widgets;
    widgets.inactive.bg_fill = fill;
    widgets.inactive.weak_bg_fill = fill;
    widgets.inactive.bg_stroke.color = outline;
    widgets.inactive.fg_stroke.color = colors.dock_button_text;
    widgets.hovered.bg_fill = hovered;
    widgets.hovered.weak_bg_fill = hovered;
    widgets.hovered.fg_stroke.color = colors.dock_button_text;
    visuals.override_text_color = Some(colors.dock_button_text);
}

impl ButtonsApp {
    /// The left commands: buttons, separators and gaps, compact or one per row.
    pub(super) fn dock_preset_list(
        &mut self,
        ui: &mut egui::Ui,
        presets: &[CommandPreset],
        action: &mut Option<PresetAction>,
    ) {
        let colors = self.colors();
        let show_actions = self.preferences.show_action_buttons;
        let locale = self.locale.clone();
        let divider_hint = crate::i18n::literal(&locale, "Right-click to edit or delete");
        let extra = if show_actions { actions_width(ui) } else { 0.0 };
        let compact = self.preferences.dock_compact;
        let min_height = if compact { 0.0 } else { DOCK_ROW_HEIGHT };
        let groups = if compact {
            compact_groups(presets)
        } else {
            (0..presets.len()).map(|index| index..index + 1).collect()
        };
        for group in groups {
            let first = group.start;
            if !presets[first].is_command() {
                let response =
                    dock_divider(ui, &presets[first], &colors).on_hover_text(&divider_hint);
                preset_button_menu(
                    ui,
                    &response,
                    &locale,
                    PresetCollection::Ssh,
                    first,
                    false,
                    action,
                );
                continue;
            }
            let labels: Vec<&str> = presets[group]
                .iter()
                .map(|preset| preset.label.as_str())
                .collect();
            dock_button_rows(ui, &labels, extra, min_height, |ui, offset, size| {
                let index = first + offset;
                let preset = &presets[index];
                let response =
                    with_tint(ui, preset.tint, |ui| dock_button(ui, size, &preset.label))
                        .help_topic("command-button")
                        .on_hover_text(preset_hover_text(&locale, preset));
                if response.clicked() {
                    *action = Some(PresetAction::Run(PresetCollection::Ssh, index));
                }
                preset_button_menu(
                    ui,
                    &response,
                    &locale,
                    PresetCollection::Ssh,
                    index,
                    show_actions,
                    action,
                );
            });
        }
    }

    /// The editor's extra controls for a left command: kind, width and tint.
    pub(super) fn preset_layout_editor(&mut self, ui: &mut egui::Ui) {
        let locale = self.locale.clone();
        wrapping_row(ui, |ui| {
            ui.spaced_small(crate::i18n::literal(&locale, "Type:"));
            for (kind, label, hint) in [
                (
                    PresetKind::Command,
                    crate::i18n::key("Button"),
                    crate::i18n::key("A button that types its command into the focused terminal."),
                ),
                (
                    PresetKind::Separator,
                    crate::i18n::key("Separator line"),
                    crate::i18n::key("A line across the panel, with the label on it if you give one. Sends nothing."),
                ),
                (
                    PresetKind::Spacer,
                    crate::i18n::key("Gap"),
                    crate::i18n::key("Empty space that starts a new row. Sends nothing."),
                ),
            ] {
                ui.selectable_value(
                    &mut self.preset_kind_draft,
                    kind,
                    crate::i18n::literal(&locale, label),
                )
                .on_hover_text(crate::i18n::literal(&locale, hint));
            }
        });
        if self.preset_kind_draft != PresetKind::Command {
            return;
        }
        ui.spaced_checkbox(
            &mut self.preset_wide_draft,
            crate::i18n::literal(&locale, "Full width (a row of its own in the compact dock)"),
        );
        ui.add_space(4.0);
        ui.spaced_label(
            RichText::new(crate::i18n::literal(
                &locale,
                "Button color, relative to the theme",
            ))
            .strong(),
        );
        let tint = &mut self.preset_tint_draft;
        ui.add(
            egui::Slider::new(&mut tint.hue, -180..=180)
                .suffix("°")
                .text(crate::i18n::literal(&locale, "Hue")),
        )
        .on_hover_text(crate::i18n::literal(
            &locale,
            "Turns the button's color around the color wheel. Grey buttons get a light tint of the new color.",
        ));
        for (value, label, hint) in [
            (
                &mut tint.saturation,
                crate::i18n::key("Saturation"),
                crate::i18n::key("More or less colorful than the theme's button."),
            ),
            (
                &mut tint.brightness,
                crate::i18n::key("Brightness"),
                crate::i18n::key("Lighter or darker than the theme's button."),
            ),
            (
                &mut tint.contrast,
                crate::i18n::key("Text contrast"),
                crate::i18n::key("Moves the label color away from (or toward) the button color."),
            ),
        ] {
            ui.add(
                egui::Slider::new(value, -100..=100)
                    .suffix("%")
                    .text(crate::i18n::literal(&locale, label)),
            )
            .on_hover_text(crate::i18n::literal(&locale, hint));
        }
        let colors = self.colors();
        wrapping_row(ui, |ui| {
            ui.spaced_small(crate::i18n::literal(&locale, "Preview:"));
            dock_visuals(ui, &colors);
            let label = if self.preset_label_draft.trim().is_empty() {
                crate::i18n::literal(&locale, "Button")
            } else {
                self.preset_label_draft.clone()
            };
            let size = (label_size(ui, &label) + 2.0 * ui.spacing().button_padding).ceil();
            let _ = dock_button(ui, size, &label);
            with_tint(ui, self.preset_tint_draft, |ui| {
                let _ = dock_button(ui, size, &label);
            });
            if !self.preset_tint_draft.is_plain()
                && ui
                    .spaced_small_button(crate::i18n::literal(&locale, "Reset color"))
                    .clicked()
            {
                self.preset_tint_draft = ButtonTint::default();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_rows_fill_the_panel_and_share_columns() {
        let rows = dock_rows(&[60.0, 70.0, 100.0, 40.0, 300.0, 40.0], 156.0, 6.0);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1, 1]);
        for row in &rows {
            let taken = row.iter().sum::<f32>() + 6.0 * (row.len() - 1) as f32;
            assert!((taken - 156.0).abs() < 0.01, "{row:?}");
        }
        assert_eq!(rows[0], [75.0, 75.0]);
        assert!(rows[1][0] >= 100.0 && rows[1][1] >= 40.0);
        assert!(dock_rows(&[], 156.0, 6.0).is_empty());
    }

    #[test]
    fn buttons_in_a_row_line_up_and_rows_never_touch() {
        let ctx = egui::Context::default();
        let labels = [
            "ls",
            "git status",
            "Claude",
            "htop",
            "A much longer command label",
            "docker commit ubuntu-dev sandbox:name-of-the-image and then some more",
            "/a/path/without/any/spaces/that/is/far/too/long/for/the/panel/deploy.sh",
            "tree",
        ];
        for (width, font) in [(104.0, 13.0), (129.0, 13.0), (192.0, 18.0), (340.0, 24.0)] {
            let mut rects = Vec::new();
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.style_mut()
                        .text_styles
                        .insert(TextStyle::Button, FontId::proportional(font));
                    ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
                    // `set_max_width` cannot shrink a central panel.
                    let panel =
                        egui::Rect::from_min_size(ui.min_rect().min, Vec2::new(width, 900.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
                        dock_button_rows(ui, &labels, 0.0, 0.0, |ui, _, size| {
                            rects.push(dock_button(ui, size, labels[rects.len()]).rect);
                        });
                    });
                });
            });
            let (left, right) = (rects[0].left(), rects[0].left() + width);
            assert_eq!(rects.len(), labels.len());
            for rect in &rects {
                assert!(rect.right() <= right + 0.1, "{width}: {rect:?}");
                assert!((rect.height() - rects[0].height()).abs() < 0.1);
            }
            for pair in rects.windows(2) {
                if pair[1].left() > pair[0].left() {
                    assert_eq!(pair[0].y_range(), pair[1].y_range(), "{width}: {pair:?}");
                    assert!(pair[1].left() - pair[0].right() > 4.0, "{width}: {pair:?}");
                } else {
                    assert!((pair[0].right() - right).abs() < 0.1, "{width}: {pair:?}");
                    assert!((pair[1].left() - left).abs() < 0.1, "{width}: {pair:?}");
                    assert!(pair[1].top() - pair[0].bottom() >= 2.9, "{width}: {pair:?}");
                }
            }
        }
    }

    #[test]
    fn plain_tint_changes_nothing_and_brightness_moves_both_ways() {
        let grey = Color32::from_rgb(60, 60, 60);
        assert_eq!(tint_color(grey, ButtonTint::default()), grey);
        let lighter = tint_color(
            grey,
            ButtonTint {
                brightness: 30,
                ..Default::default()
            },
        );
        let darker = tint_color(
            grey,
            ButtonTint {
                brightness: -30,
                ..Default::default()
            },
        );
        assert!(lighter.r() > grey.r() && darker.r() < grey.r());
    }

    #[test]
    fn hue_on_grey_gives_a_tint_and_contrast_pushes_text_away() {
        let grey = Color32::from_rgb(60, 60, 60);
        let tinted = tint_color(
            grey,
            ButtonTint {
                hue: 120,
                ..Default::default()
            },
        );
        assert!(
            tinted.g() > tinted.r() && tinted.g() > tinted.b(),
            "{tinted:?}"
        );
        let text = Color32::from_rgb(180, 180, 180);
        let more = contrast_text(text, grey, 50);
        let less = contrast_text(text, grey, -100);
        assert!(more.r() > text.r());
        assert!(
            less.r() < text.r() && less.r() > grey.r(),
            "never invisible"
        );
    }

    #[test]
    fn separators_gaps_and_wide_buttons_get_rows_of_their_own() {
        let button = CommandPreset::new("a", "a", true);
        let wide = CommandPreset {
            wide: true,
            ..button.clone()
        };
        let line = CommandPreset {
            kind: PresetKind::Separator,
            ..Default::default()
        };
        let presets = [
            button.clone(),
            button.clone(),
            line,
            button.clone(),
            wide,
            button,
        ];
        assert_eq!(compact_groups(&presets), [0..2, 2..3, 3..4, 4..5, 5..6]);
    }

    #[test]
    fn dividers_save_without_a_command_and_never_send() {
        let line = CommandPreset {
            kind: PresetKind::Separator,
            label: " Servers ".into(),
            command: "rm -rf /".into(),
            ..Default::default()
        }
        .normalized()
        .expect("a separator needs no command");
        assert_eq!(line.label, "Servers");
        assert!(line.command.is_empty() && !line.send_enter);
        let gap = CommandPreset {
            kind: PresetKind::Spacer,
            label: "x".into(),
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert!(gap.label.is_empty());
        // Old files have no kind or tint, and new plain entries write none.
        let old: CommandPreset =
            serde_json::from_str(r#"{"label":"ls","command":"ls","send_enter":true}"#).unwrap();
        assert!(old.is_command() && old.tint.is_plain());
        let saved = serde_json::to_string(&old).unwrap();
        assert!(!saved.contains("kind") && !saved.contains("tint") && !saved.contains("wide"));
    }
}
