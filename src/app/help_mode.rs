//! Help mode ("point at anything") and the guided tour.
//!
//! Texts: `help_topics.rs`. What is on screen: `crate::ui_help`, which the
//! `ui_text` widgets fill in while either is on. Neither changes the layout:
//! everything here is drawn over the window, so no shell is resized.
//!
//! In help mode clicks in the main window are dropped before egui sees them
//! ([`ButtonsApp::filter_help_input`]), so pointing around can't change
//! anything. The Settings window is its own viewport; clicks work there.

use super::help_topics::{self, Place, Topic};
use super::*;
use crate::ui_help::{self, Mark, MarkKey};
use egui::{Id, LayerId, Order, Pos2, Rect};

const CARD_WIDTH: f32 = 330.0;
const CARD_MARGIN: f32 = 14.0;
/// Space between a card and what it explains, and the window edge.
const CARD_GAP: f32 = 10.0;
/// Height of the tour's button row, with the gap above it.
const BUTTON_ROW: f32 = 46.0;

#[derive(Default)]
pub(super) struct HelpMode {
    on: bool,
    /// The tour stop on screen: an ID from `help_topics::TOUR`.
    tour: Option<&'static str>,
    /// The stops that were on screen in the last frame.
    tour_shown: Vec<&'static str>,
    /// Where clicks still work in help mode: `CLICKABLE` and its banner.
    clickable: Vec<Rect>,
    /// Dropped a press, so its release goes too.
    dropped_press: bool,
}

impl HelpMode {
    pub(super) fn touring(&self) -> bool {
        self.tour.is_some()
    }
}

/// What the pointer is on.
struct Pointed {
    topic: &'static Topic,
    rect: Rect,
    /// The open menu it is in or opened: the card goes beside it.
    menu: Option<Rect>,
    /// The card is about the section; the control's tooltip says more.
    own_tooltip: bool,
}

enum TourStep {
    Back,
    Next,
    Close,
    HelpMode,
}

impl ButtonsApp {
    pub(super) fn set_help_mode(&mut self, ctx: &egui::Context, on: bool) {
        self.help.on = on;
        self.help.clickable.clear();
        if on {
            self.help.tour = None;
        }
        ctx.request_repaint();
    }

    pub(super) fn start_tour(&mut self, ctx: &egui::Context) {
        self.set_help_mode(ctx, false);
        self.help.tour = help_topics::TOUR.first().copied();
    }

    /// Start of a frame: record controls only while something needs them.
    pub(super) fn begin_help(&mut self, ctx: &egui::Context) {
        let was = ui_help::active(ctx);
        let active = self.help.on || self.help.touring();
        ui_help::set_active(ctx, active, self.help.on);
        if was && !self.help.on {
            set_tooltip_delay(ctx, TooltipDelay::Normal);
        }
    }

    /// Drops clicks in the main window while help mode is on, except where
    /// `clickable` says. Right-clicks stay: they open menus worth reading.
    pub(super) fn filter_help_input(&mut self, input: &mut egui::RawInput) {
        if input.viewport_id != egui::ViewportId::ROOT {
            return;
        }
        let help = &mut self.help;
        if !help.on && !help.dropped_press {
            return;
        }
        let settings_here = self.show_settings && self.settings_embedded;
        input.events.retain(|event| {
            let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary | egui::PointerButton::Middle,
                pressed,
                ..
            } = event
            else {
                return true;
            };
            if *pressed {
                let allowed =
                    !help.on || settings_here || help.clickable.iter().any(|r| r.contains(*pos));
                help.dropped_press = !allowed;
                allowed
            } else {
                !std::mem::take(&mut help.dropped_press)
            }
        });
    }

    /// Keys that belong to help while it is open. True when the tour is up:
    /// no app shortcut may run behind it.
    pub(super) fn help_keys(&mut self, ctx: &egui::Context) -> bool {
        let key = |key| ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        if self.help.on && key(egui::Key::Escape) {
            self.set_help_mode(ctx, false);
        }
        if !self.help.touring() {
            return false;
        }
        if key(egui::Key::Escape) {
            self.tour_step(ctx, TourStep::Close);
        } else if key(egui::Key::ArrowRight) || key(egui::Key::Enter) {
            self.tour_step(ctx, TourStep::Next);
        } else if key(egui::Key::ArrowLeft) {
            self.tour_step(ctx, TourStep::Back);
        }
        true
    }

    /// The "? Help mode" switch in the menu bar.
    pub(super) fn help_mode_button(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let response = ui.spaced_selectable_label(
            self.help.on,
            crate::i18n::literal(&self.locale, "? Help mode"),
        );
        if response
            .on_hover_text(crate::i18n::literal(
                &self.locale,
                "Point at any button or panel to see what it does. Esc leaves.",
            ))
            .clicked()
        {
            self.set_help_mode(ctx, !self.help.on);
        }
    }

    /// Help → Take the tour.
    pub(super) fn tour_menu_item(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if ui
            .spaced_button(crate::i18n::literal(&self.locale, "Take the tour"))
            .clicked()
        {
            self.start_tour(ctx);
            ui.close_menu();
        }
    }

    /// End of the main window's frame. `workspace` is the terminal area.
    pub(super) fn help_overlay(&mut self, ctx: &egui::Context, workspace: Option<Rect>) {
        if self.show_localization_onboarding {
            return;
        }
        if self.help.on {
            self.help.clickable = ui_help::marks(ctx)
                .iter()
                .filter(|mark| {
                    self.topic_of(mark, Place::Main)
                        .is_some_and(|topic| CLICKABLE.contains(&topic.id))
                })
                .map(|mark| mark.rect)
                .collect();
            self.hover_card(ctx, Place::Main);
            self.help_banner(ctx, workspace.unwrap_or_else(|| ctx.screen_rect()));
        } else if self.help.touring() {
            self.tour_card(ctx);
        }
    }

    /// Outlines what the pointer is on and explains it in a card beside it.
    pub(super) fn hover_card(&mut self, ctx: &egui::Context, place: Place) {
        if !self.help.on {
            return;
        }
        // The windows share one tooltip setting: only the one with the
        // pointer sets it, or they would undo each other every frame.
        let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
            return;
        };
        let marks = ui_help::marks(ctx);
        let pointed = self.pointed_at(ctx, place, &marks, pointer);
        // A control's own tooltip would repeat the card. Without a card it is
        // (part of) the help, so show it right away.
        set_tooltip_delay(
            ctx,
            if pointed.as_ref().is_some_and(|pointed| !pointed.own_tooltip) {
                TooltipDelay::Never
            } else {
                TooltipDelay::AtOnce
            },
        );
        let Some(pointed) = pointed else {
            return;
        };
        let accent = self.colors().accent;
        ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("help-outline")))
            .rect_stroke(
                pointed.rect.expand(2.0).intersect(ctx.screen_rect()),
                4.0,
                Stroke::new(2.0_f32, accent),
                egui::StrokeKind::Inside,
            );
        let size = self.card_size(ctx, pointed.topic, false);
        let pos = place_card(
            ctx.screen_rect(),
            pointed.rect,
            pointed.menu,
            size,
            Some(pointer),
        );
        egui::Area::new(Id::new("help-card"))
            .order(Order::Tooltip)
            .interactable(false)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                self.card_frame().show(ui, |ui| {
                    ui.set_width(CARD_WIDTH);
                    self.card_text(ui, pointed.topic);
                });
            });
    }

    fn pointed_at(
        &self,
        ctx: &egui::Context,
        place: Place,
        marks: &[Mark],
        pointer: Pos2,
    ) -> Option<Pointed> {
        let control = marks
            .iter()
            .filter(|mark| mark.hovered && mark.widget.is_some())
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
        // A tall menu can cover the button that opened it. Until the pointer
        // moves off the button, that button is still what it points at.
        let opener = marks
            .iter()
            .find(|mark| mark.menu.is_some() && mark.rect.contains(pointer));
        if let Some(mark) = opener.or(control) {
            if let Some(topic) = self.topic_of(mark, place) {
                return Some(Pointed {
                    // It shows the command behind the button.
                    own_tooltip: topic.id == "command-button",
                    topic,
                    rect: mark.rect,
                    menu: self.menu_around(ctx, mark),
                });
            }
        }
        let region = marks
            .iter()
            .filter(|mark| mark.hovered && mark.widget.is_none())
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
        if let Some(mark) = region {
            return Some(Pointed {
                own_tooltip: control.is_some(),
                topic: self.topic_of(mark, place)?,
                rect: mark.rect,
                menu: self.menu_around(ctx, mark),
            });
        }
        // A control without a text here still has its own tooltip.
        if control.is_some() || place != Place::Main {
            return None;
        }
        if ctx
            .layer_id_at(pointer)
            .is_some_and(|layer| layer.order != Order::Background)
        {
            return None;
        }
        AREAS
            .iter()
            .chain(&["terminal"])
            .find_map(|id| {
                let rect = self.area_rect(ctx, id, Some(pointer))?;
                rect.contains(pointer).then_some((id, rect))
            })
            .and_then(|(id, rect)| {
                Some(Pointed {
                    topic: help_topics::topic(id)?,
                    rect,
                    menu: None,
                    own_tooltip: false,
                })
            })
    }

    fn topic_of(&self, mark: &Mark, place: Place) -> Option<&'static Topic> {
        match &mark.key {
            MarkKey::Topic(id) => help_topics::topic(id),
            MarkKey::Label(label) => help_topics::topic_for_label(&self.locale, label, place),
        }
    }

    /// What the card goes beside instead of over: the open menus with their
    /// submenus, or the left panel's column of buttons.
    fn menu_around(&self, ctx: &egui::Context, mark: &Mark) -> Option<Rect> {
        if mark.layer.order == Order::Background {
            return mark.menu.or_else(|| {
                self.area_rect(ctx, "left-panel", None)
                    .filter(|panel| panel.contains_rect(mark.rect))
            });
        }
        let own = [Id::new("help-banner"), Id::new("help-card")];
        ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .into_iter()
                .filter(|layer| layer.order == mark.layer.order && !own.contains(&layer.id))
                .filter_map(|layer| memory.area_rect(layer.id))
                .reduce(Rect::union)
        })
    }

    /// A panel or pane of the main window, if it is on screen.
    fn area_rect(&self, ctx: &egui::Context, id: &str, pointer: Option<Pos2>) -> Option<Rect> {
        #[cfg(target_arch = "wasm32")]
        let _ = pointer;
        let panel = |id: &'static str| {
            egui::containers::panel::PanelState::load(ctx, Id::new(id)).map(|state| state.rect)
        };
        match id {
            "menu-bar" => panel("menu"),
            #[cfg(not(target_arch = "wasm32"))]
            "tabs" => panel("tabs"),
            "top-commands" if self.preferences.show_presets => panel("presets"),
            #[cfg(not(target_arch = "wasm32"))]
            "left-panel" if self.preferences.show_sidebar => self.dock_overlay_rect.or_else(|| {
                panel(if self.preferences.dock_auto_hide {
                    "command_dock_rail"
                } else {
                    "command_dock"
                })
            }),
            "status-bar" => panel("status"),
            #[cfg(not(target_arch = "wasm32"))]
            "terminal" => {
                let under_pointer = pointer.and_then(|pointer| {
                    self.pane_rects.values().find(|rect| rect.contains(pointer))
                });
                let focused = self.tabs.get(self.focused).map(|tab| tab.id);
                under_pointer
                    .or_else(|| {
                        focused
                            .filter(|_| pointer.is_none())
                            .and_then(|id| self.pane_rects.get(&id))
                    })
                    .copied()
            }
            _ => None,
        }
        .filter(|rect| rect.is_positive())
    }

    fn help_banner(&mut self, ctx: &egui::Context, workspace: Rect) {
        let mut leave = false;
        let mut tour = false;
        let banner = egui::Area::new(Id::new("help-banner"))
            .order(Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(workspace.center_top() + egui::vec2(0.0, 8.0))
            .show(ctx, |ui| {
                self.card_frame().inner_margin(8.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // As tall as the buttons, so the text lines up.
                        ui.set_height(
                            ui.text_style_height(&TextStyle::Button)
                                + 2.0 * ui.spacing().button_padding.y,
                        );
                        ui.spaced_label(crate::i18n::literal(
                            &self.locale,
                            "Point at anything to see what it does. Clicks are off, except Settings.",
                        ));
                        leave = ui
                            .button(crate::i18n::literal(&self.locale, "Leave (Esc)"))
                            .clicked();
                        tour = ui
                            .button(crate::i18n::literal(&self.locale, "Take the tour"))
                            .clicked();
                    });
                });
            });
        self.help.clickable.push(banner.response.rect);
        if tour {
            self.start_tour(ctx);
        } else if leave {
            self.set_help_mode(ctx, false);
        }
    }

    // ----- Tour -----

    /// The stops that are on screen now, with what each points at.
    fn tour_stops(&self, ctx: &egui::Context) -> Vec<(&'static str, Option<Rect>)> {
        let marks = ui_help::marks(ctx);
        help_topics::TOUR
            .iter()
            .filter_map(|id| {
                if *id == "welcome" {
                    return Some((*id, None));
                }
                let rect = self.area_rect(ctx, id, None).or_else(|| {
                    // Controls sharing a topic ("−", "2", "+") light up as
                    // one, unless the bar wrapped between them.
                    marks
                        .iter()
                        .filter(|mark| {
                            self.topic_of(mark, Place::Main)
                                .is_some_and(|topic| topic.id == *id)
                        })
                        .map(|mark| mark.rect)
                        .reduce(|all, rect| {
                            if all.y_range().intersects(rect.y_range()) {
                                all.union(rect)
                            } else {
                                all
                            }
                        })
                })?;
                Some((*id, Some(rect)))
            })
            .collect()
    }

    fn tour_step(&mut self, ctx: &egui::Context, step: TourStep) {
        let stops = help_topics::TOUR;
        let now = self
            .help
            .tour
            .and_then(|id| stops.iter().position(|stop| *stop == id))
            .unwrap_or(0);
        // `tour_card` moves on from a hidden stop, so Back must not land on
        // one: it would bounce.
        self.help.tour = match step {
            TourStep::Next => stops.get(now + 1).copied(),
            TourStep::Back => stops[..now]
                .iter()
                .rev()
                .find(|id| self.help.tour_shown.contains(id))
                .copied()
                .or(self.help.tour),
            TourStep::Close | TourStep::HelpMode => None,
        };
        if matches!(step, TourStep::HelpMode) {
            self.set_help_mode(ctx, true);
        }
        ctx.request_repaint();
    }

    fn tour_card(&mut self, ctx: &egui::Context) {
        let stops = self.tour_stops(ctx);
        self.help.tour_shown = stops.iter().map(|(id, _)| *id).collect();
        let order = |id: &str| help_topics::TOUR.iter().position(|stop| *stop == id);
        // A stop that is hidden (no left panel) gives way to the next one.
        let wanted = self.help.tour.and_then(order);
        let Some(index) = stops.iter().position(|(id, _)| order(id) >= wanted) else {
            self.help.tour = None;
            return;
        };
        let (id, target) = stops[index];
        self.help.tour = Some(id);
        let Some(topic) = help_topics::topic(id) else {
            self.help.tour = None;
            return;
        };
        let screen = ctx.screen_rect();
        let accent = self.colors().accent;
        let hole = target.map(|rect| rect.expand(4.0).intersect(screen));
        // Covers the window: nothing behind the tour reacts to the mouse.
        egui::Area::new(Id::new("tour-shade"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, egui::Sense::click_and_drag());
                let shade = Color32::from_black_alpha(165);
                let painter = ui.painter();
                match hole {
                    Some(hole) => {
                        for part in around_hole(screen, hole) {
                            painter.rect_filled(part, 0.0, shade);
                        }
                        painter.rect_stroke(
                            hole,
                            4.0,
                            Stroke::new(3.0_f32, accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                    None => {
                        painter.rect_filled(screen, 0.0, shade);
                    }
                }
            });
        let size = self.card_size(ctx, topic, true);
        let pos = match hole {
            Some(hole) => place_card(screen, hole, None, size, None),
            None => screen.center() - size * 0.5,
        };
        let mut step = None;
        egui::Area::new(Id::new("tour-card"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                self.card_frame().show(ui, |ui| {
                    ui.set_width(CARD_WIDTH);
                    self.card_text(ui, topic);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.set_height(BUTTON_ROW - 16.0);
                        let last = index + 1 == stops.len();
                        ui.small(format!("{} / {}", index + 1, stops.len()));
                        if !last
                            && ui
                                .button(crate::i18n::literal(&self.locale, "Skip"))
                                .clicked()
                        {
                            step = Some(TourStep::Close);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let next = if last {
                                crate::i18n::literal(&self.locale, "Done")
                            } else {
                                crate::i18n::literal(&self.locale, "Next")
                            };
                            let next =
                                egui::Button::new(RichText::new(next).color(readable_on(accent)))
                                    .fill(accent);
                            if ui.add(next).clicked() {
                                step = Some(TourStep::Next);
                            }
                            if last {
                                if ui
                                    .button(crate::i18n::literal(&self.locale, "Try help mode"))
                                    .clicked()
                                {
                                    step = Some(TourStep::HelpMode);
                                }
                            } else if index > 0
                                && ui
                                    .button(crate::i18n::literal(&self.locale, "Back"))
                                    .clicked()
                            {
                                step = Some(TourStep::Back);
                            }
                        });
                    });
                });
            });
        if let Some(step) = step {
            self.tour_step(ctx, step);
        }
    }

    // ----- Card -----

    fn card_frame(&self) -> egui::Frame {
        let colors = self.colors();
        egui::Frame::new()
            .fill(colors.panel.to_opaque())
            .stroke(Stroke::new(1.5_f32, colors.accent))
            .corner_radius(8.0)
            .inner_margin(CARD_MARGIN)
    }

    /// Title, what it is and how to use it, wrapped to the card.
    fn card_lines(&self, ctx: &egui::Context, topic: &Topic) -> Vec<std::sync::Arc<egui::Galley>> {
        let ink = readable_on(self.colors().panel);
        let family = self
            .font_catalog
            .font_family(&self.preferences.typography.shell, false);
        let size = self.preferences.typography.shell.size.max(13.0);
        let text = |english: &str| crate::i18n::literal(&self.locale, english);
        let mut lines = vec![
            (text(topic.title), size * 1.25, 1.0),
            (text(topic.what), size, 1.0),
        ];
        if !topic.how.is_empty() {
            lines.push((text(topic.how), size, 0.72));
        }
        ctx.fonts(|fonts| {
            lines
                .into_iter()
                .map(|(text, size, strength)| {
                    fonts.layout(
                        text,
                        FontId::new(size, family.clone()),
                        ink.gamma_multiply(strength),
                        CARD_WIDTH,
                    )
                })
                .collect()
        })
    }

    fn card_text(&self, ui: &mut egui::Ui, topic: &Topic) {
        ui.spacing_mut().item_spacing.y = 6.0;
        for line in self.card_lines(ui.ctx(), topic) {
            ui.add(egui::Label::new(line).selectable(false));
        }
    }

    /// The card's size before it is drawn, so it never jumps into place.
    fn card_size(&self, ctx: &egui::Context, topic: &Topic, buttons: bool) -> Vec2 {
        let lines = self.card_lines(ctx, topic);
        let text: f32 = lines.iter().map(|line| line.size().y).sum();
        let gaps = 6.0 * lines.len().saturating_sub(1) as f32;
        let row = if buttons { BUTTON_ROW } else { 0.0 };
        egui::vec2(CARD_WIDTH, text + gaps + row) + Vec2::splat(2.0 * CARD_MARGIN + 3.0)
    }
}

/// Controls that work in help mode: the way out, and Settings, which opens in
/// its own window to look around in.
const CLICKABLE: [&str; 2] = ["help-mode", "settings"];

/// Panels help mode explains when the pointer is on no control.
const AREAS: [&str; 5] = [
    "menu-bar",
    "tabs",
    "top-commands",
    "left-panel",
    "status-bar",
];

enum TooltipDelay {
    Normal,
    AtOnce,
    Never,
}

fn set_tooltip_delay(ctx: &egui::Context, delay: TooltipDelay) {
    let normal = egui::style::Interaction::default();
    let (delay, grace) = match delay {
        TooltipDelay::Normal => (normal.tooltip_delay, normal.tooltip_grace_time),
        // Long enough for a card to turn the tooltip off first: once open,
        // egui keeps a tooltip open.
        TooltipDelay::AtOnce => (0.15, 0.0),
        // A day: egui turns this into a timer, which infinity would break.
        TooltipDelay::Never => (86_400.0, 0.0),
    };
    if ctx.style().interaction.tooltip_delay != delay {
        ctx.style_mut(|style| {
            style.interaction.tooltip_delay = delay;
            style.interaction.tooltip_grace_time = grace;
        });
        // A resting pointer draws nothing more by itself.
        ctx.request_repaint();
    }
}

/// The window without `hole`, as four rectangles.
fn around_hole(screen: Rect, hole: Rect) -> [Rect; 4] {
    [
        Rect::from_min_max(screen.min, egui::pos2(screen.right(), hole.top())),
        Rect::from_min_max(egui::pos2(screen.left(), hole.bottom()), screen.max),
        Rect::from_min_max(
            egui::pos2(screen.left(), hole.top()),
            egui::pos2(hole.left(), hole.bottom()),
        ),
        Rect::from_min_max(
            egui::pos2(hole.right(), hole.top()),
            egui::pos2(screen.right(), hole.bottom()),
        ),
    ]
}

/// Where a card goes: below, above, right or left of `target`, whichever has
/// room first; beside `menu`, level with the target, when there is one.
/// Something as big as a pane gets the card inside it, on the half the
/// pointer is not in.
fn place_card(
    screen: Rect,
    target: Rect,
    menu: Option<Rect>,
    size: Vec2,
    pointer: Option<Pos2>,
) -> Pos2 {
    let avoid = menu.map_or(target, |menu| menu.union(target));
    let bounds = screen.shrink(CARD_GAP);
    let clamp = |pos: Pos2| {
        egui::pos2(
            pos.x
                .min(bounds.right() - size.x)
                .max(bounds.left().min(bounds.right())),
            pos.y
                .min(bounds.bottom() - size.y)
                .max(bounds.top().min(bounds.bottom())),
        )
    };
    let below = avoid.bottom() + CARD_GAP;
    let above = avoid.top() - CARD_GAP - size.y;
    let right = avoid.right() + CARD_GAP;
    let left = avoid.left() - CARD_GAP - size.x;
    let wide = avoid.width() > size.x * 1.5;
    let x = if wide {
        // A long bar: near the pointer rather than at its far left.
        pointer.map_or(avoid.center().x, |pointer| pointer.x) - size.x * 0.5
    } else {
        avoid.left()
    };
    let fits_right = right + size.x <= bounds.right();
    let fits_left = left >= bounds.left();
    if menu.is_some() && fits_right {
        clamp(egui::pos2(right, target.top()))
    } else if menu.is_some() && fits_left {
        clamp(egui::pos2(left, target.top()))
    } else if below + size.y <= bounds.bottom() {
        clamp(egui::pos2(x, below))
    } else if above >= bounds.top() {
        clamp(egui::pos2(x, above))
    } else if fits_right {
        clamp(egui::pos2(right, avoid.top()))
    } else if fits_left {
        clamp(egui::pos2(left, avoid.top()))
    } else {
        let inside = avoid.intersect(bounds);
        let y = match pointer {
            None => inside.center().y - size.y * 0.5,
            Some(pointer) if pointer.y < inside.center().y => inside.bottom() - size.y - CARD_GAP,
            Some(_) => inside.top() + CARD_GAP,
        };
        clamp(egui::pos2(inside.center().x - size.x * 0.5, y))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "help_tests.rs"]
mod tests;
