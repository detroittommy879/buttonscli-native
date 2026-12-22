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
/// apart, and stretches each row's buttons evenly so both panel edges line
/// up. Returns the final widths, row by row.
fn justified_rows(widths: &[f32], available: f32, gap: f32) -> Vec<Vec<f32>> {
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
        let taken = row.iter().sum::<f32>() + gap * (row.len() - 1) as f32;
        // Whole points keep outlines crisp.
        let extra = ((available - taken) / row.len() as f32).floor().max(0.0);
        for width in row.iter_mut() {
            *width += extra;
        }
    }
    rows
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
        let mut entry =
            |ui: &mut egui::Ui, index: usize, preset: &CommandPreset, width: Option<f32>| {
                if !preset.is_command() {
                    let response = dock_divider(ui, preset, &colors).on_hover_text(&divider_hint);
                    preset_button_menu(
                        ui,
                        &response,
                        &locale,
                        PresetCollection::Ssh,
                        index,
                        false,
                        action,
                    );
                    return;
                }
                let response = with_tint(ui, preset.tint, |ui| {
                    let (width, height) = match width {
                        Some(width) => (width, ui.spacing().interact_size.y),
                        None => {
                            let action_width = if show_actions { 24.0 } else { 0.0 };
                            (ui.available_width() - action_width - 4.0, 30.0)
                        }
                    };
                    let button = crate::ui_text::button(ui, &preset.label);
                    ui.add_sized([width.max(40.0), height], button)
                })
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
            };
        if self.preferences.dock_compact {
            for group in compact_groups(presets) {
                let first = group.start;
                let preset = &presets[first];
                if group.len() == 1 && placement(preset) == Placement::OwnRow {
                    if preset.is_command() {
                        ui.horizontal(|ui| entry(ui, first, preset, None));
                    } else {
                        entry(ui, first, preset, None);
                    }
                    continue;
                }
                let gap = ui.spacing().item_spacing.x;
                let actions = if show_actions { 24.0 + gap } else { 0.0 };
                let padding = 2.0 * ui.spacing().button_padding.x + 2.0;
                let widths: Vec<f32> = group
                    .clone()
                    .map(|index| {
                        let text = crate::ui_text::spaced_text(ui, &presets[index].label);
                        let galley = text.into_galley(
                            ui,
                            Some(egui::TextWrapMode::Extend),
                            f32::INFINITY,
                            egui::TextStyle::Button,
                        );
                        (galley.size().x + padding + actions).ceil()
                    })
                    .collect();
                let mut index = first;
                for row in justified_rows(&widths, ui.available_width(), gap) {
                    ui.horizontal(|ui| {
                        for width in row {
                            entry(ui, index, &presets[index], Some(width - actions));
                            index += 1;
                        }
                    });
                }
            }
        } else {
            for (index, preset) in presets.iter().enumerate() {
                if preset.is_command() {
                    ui.horizontal(|ui| entry(ui, index, preset, None));
                } else {
                    entry(ui, index, preset, None);
                }
            }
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
            ui.visuals_mut().widgets.inactive.weak_bg_fill = colors.dock_button;
            ui.visuals_mut().widgets.inactive.bg_fill = colors.dock_button;
            ui.visuals_mut().widgets.hovered.weak_bg_fill = colors.dock_button_hover;
            ui.visuals_mut().widgets.hovered.bg_fill = colors.dock_button_hover;
            ui.visuals_mut().override_text_color = Some(colors.dock_button_text);
            let label = if self.preset_label_draft.trim().is_empty() {
                crate::i18n::literal(&locale, "Button")
            } else {
                self.preset_label_draft.clone()
            };
            let _ = ui.spaced_button(&label);
            with_tint(ui, self.preset_tint_draft, |ui| {
                let _ = ui.spaced_button(&label);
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
    fn justified_rows_fill_the_panel_and_keep_order() {
        let rows = justified_rows(&[60.0, 80.0, 100.0, 300.0, 40.0], 156.0, 6.0);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 1, 1]);
        for row in &rows {
            let taken = row.iter().sum::<f32>() + 6.0 * (row.len() - 1) as f32;
            assert!((154.0..=156.0).contains(&taken), "{row:?}");
        }
        assert!(justified_rows(&[], 156.0, 6.0).is_empty());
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
