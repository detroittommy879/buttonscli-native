//! Apply zone tracking before layout, so widget bounds and wrapping follow the text.
use egui::{Color32, Id, Response, RichText, Ui, WidgetText};

const SPACING_KEY: &str = "buttonscli-zone-letter-spacing";

pub(crate) fn set_default_spacing(ctx: &egui::Context, spacing: f32) {
    ctx.data_mut(|data| data.insert_temp(Id::new(SPACING_KEY), spacing));
}

pub(crate) fn set_zone_spacing(ui: &Ui, spacing: f32) {
    let stamp = (
        ui.ctx().viewport_id(),
        ui.ctx().cumulative_pass_nr(),
        spacing,
    );
    ui.data_mut(|data| data.insert_temp(ui.stack().id.with(SPACING_KEY), stamp));
}

pub(crate) fn spaced_text(ui: &Ui, text: impl Into<WidgetText>) -> WidgetText {
    let viewport = ui.ctx().viewport_id();
    let pass = ui.ctx().cumulative_pass_nr();
    let spacing = ui.data(|data| {
        ui.stack()
            .iter()
            .find_map(|stack| {
                data.get_temp::<(egui::ViewportId, u64, f32)>(stack.id.with(SPACING_KEY))
                    .filter(|stamp| stamp.0 == viewport && stamp.1 == pass)
                    .map(|stamp| stamp.2)
            })
            .or_else(|| data.get_temp::<f32>(Id::new(SPACING_KEY)))
            .unwrap_or(0.0)
    });
    let text = text.into();
    if spacing == 0.0 {
        return text;
    }
    match text {
        WidgetText::RichText(text) => text.extra_letter_spacing(spacing).into(),
        WidgetText::LayoutJob(mut job) => {
            for section in &mut job.sections {
                section.format.extra_letter_spacing += spacing;
            }
            job.into()
        }
        galley @ WidgetText::Galley(_) => galley,
    }
}

/// The text help mode looks a control up by; `None` while help is off.
fn help_label(ui: &Ui, text: &WidgetText) -> Option<String> {
    crate::ui_help::active(ui.ctx()).then(|| text.text().to_owned())
}

/// Draws a control and notes it for help mode.
fn noted(
    ui: &mut Ui,
    text: impl Into<WidgetText>,
    add: impl FnOnce(&mut Ui, WidgetText) -> Response,
) -> Response {
    let text = text.into();
    let label = help_label(ui, &text);
    let text = spaced_text(ui, text);
    let response = add(ui, text);
    crate::ui_help::label(&response, label);
    response
}

pub(crate) fn button(ui: &Ui, text: impl Into<WidgetText>) -> egui::Button<'static> {
    egui::Button::new(spaced_text(ui, text))
}

/// A button the theme cannot restyle: white text on near-black with a
/// white outline. For Cancel, Undo, Discard and Revert, so a generated or
/// half-edited theme can never make the way back unreadable.
pub(crate) fn safe_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text: String = text.into();
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals;
        let outline = egui::Stroke::new(1.0f32, Color32::WHITE);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, Color32::from_rgb(16, 16, 16)),
            (&mut visuals.widgets.hovered, Color32::from_rgb(58, 58, 58)),
            (&mut visuals.widgets.active, Color32::from_rgb(90, 90, 90)),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = outline;
            widget.fg_stroke = outline;
        }
        visuals.widgets.noninteractive.fg_stroke = outline;
        let label = RichText::new(text).color(Color32::WHITE);
        ui.add(button(ui, label))
    })
    .inner
}

/// Whether `ui` is inside a menu (right-click, toolbar or menu bar).
pub(crate) fn in_menu(ui: &Ui) -> bool {
    ui.stack().contained_in(egui::UiKind::Menu)
}

/// A list to pick from, for any place including menus. Use it instead of
/// `ComboBox` in code a menu can show.
///
/// egui 0.31 allows no popup inside a menu: a menu closes on any press
/// outside its own rectangle, and a combo box's list is drawn outside it. A
/// click on such an item closed the menu before the click counted, so some
/// items worked and others did nothing, depending on where the menu stood.
/// The combo box also stayed "open", which kept keys from the terminal. So
/// in a menu the list folds out in the menu itself, and stays open, so
/// several choices can be tried.
pub(crate) fn drop_down(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: impl Into<WidgetText>,
    width: Option<f32>,
    contents: impl FnOnce(&mut Ui),
) {
    if in_menu(ui) {
        egui::CollapsingHeader::new(selected)
            .id_salt(id_salt)
            .show(ui, |ui| {
                let height = ui.spacing().combo_height;
                // The minimum matters in a row, where little height is "free".
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(ui, contents);
            });
        return;
    }
    let mut combo = egui::ComboBox::from_id_salt(id_salt).selected_text(selected);
    if let Some(width) = width {
        combo = combo.width(width);
    }
    combo.show_ui(ui, contents);
}

/// egui remembers one open popup until something closes it. When the widget
/// that owned it is gone (its menu, page or window closed), nothing does, and
/// an "open" popup keeps every key from the terminal. Closes it when no
/// popup is on screen. With other native windows open the popup may be
/// theirs, so it is left alone.
pub(crate) fn close_lost_popup(ctx: &egui::Context) {
    let lost = ctx.memory(|memory| {
        memory.any_popup_open()
            && !memory
                .areas()
                .visible_layer_ids()
                .iter()
                .any(|layer| layer.order == egui::Order::Foreground)
    });
    if lost && ctx.input(|input| input.raw.viewports.len() <= 1) {
        ctx.memory_mut(|memory| memory.close_popup());
    }
}

pub(crate) trait SpacedUi {
    fn spaced_label(&mut self, text: impl Into<WidgetText>) -> Response;
    fn spaced_heading(&mut self, text: impl Into<RichText>) -> Response;
    fn spaced_small(&mut self, text: impl Into<RichText>) -> Response;
    #[cfg(not(target_arch = "wasm32"))]
    fn spaced_strong(&mut self, text: impl Into<RichText>) -> Response;
    fn spaced_weak(&mut self, text: impl Into<RichText>) -> Response;
    fn spaced_colored_label(&mut self, color: Color32, text: impl Into<RichText>) -> Response;
    fn spaced_button(&mut self, text: impl Into<WidgetText>) -> Response;
    fn spaced_small_button(&mut self, text: impl Into<WidgetText>) -> Response;
    fn spaced_selectable_label(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response;
    fn spaced_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response;
    fn spaced_checkbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response;
    fn spaced_radio_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response;
    fn spaced_menu_button<R>(
        &mut self,
        text: impl Into<WidgetText>,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>>;
    /// A top-level menu button with its own open state, for toolbars that are
    /// not a menu bar (status bar, tab strip). Never call it inside a menu.
    fn solo_menu_button<R>(
        &mut self,
        id_salt: impl std::hash::Hash,
        text: impl Into<WidgetText>,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>>;
}

/// egui 0.31 keys `menu_button` state by the parent `Ui`, so every sibling
/// menu button acts as one menu bar: once one opens, hovering any other opens
/// it. The open menu is also keyed by the button's auto ID, which shifts when
/// earlier widgets appear, leaving an invisible "open" menu that turns every
/// hover into a click. Here each button owns its state under a stable ID and
/// re-keys its own open menu to the button's current ID.
pub(crate) fn solo_menu_button<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    text: impl Into<WidgetText>,
    contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let bar_id = ui.id().with(("buttonscli-solo-menu", id_salt));
    let mut state = egui::menu::BarState::load(ui.ctx(), bar_id);
    let text = text.into();
    let label = help_label(ui, &text);
    let mut button = egui::Button::new(spaced_text(ui, text));
    if state.is_some() {
        button = button
            .fill(ui.visuals().widgets.open.weak_bg_fill)
            .stroke(ui.visuals().widgets.open.bg_stroke);
    }
    let response = ui.add(button);
    crate::ui_help::drive_menu(&response, &mut state);
    crate::ui_help::label(&response, label);
    // egui flips a menu upward only as far as the bottom row of the screen,
    // so a menu from a wrapped status bar covered its own button and the
    // buttons around it. Open menus in the lower half above their button.
    let screen = ui.ctx().screen_rect();
    let above = response.rect.center().y > screen.center().y;
    if let Some(root) = state.as_mut() {
        root.id = response.id;
        if above {
            let mut menu = root.menu_state.write();
            let height = menu.rect.height();
            if height > 0.0 {
                let top = (response.rect.top() - height).max(screen.top());
                menu.rect = menu.rect.translate(egui::vec2(0.0, top - menu.rect.top()));
            }
        }
    }
    let mut anchor = response.clone();
    if above {
        // egui places a menu that would pass the screen bottom at
        // `screen.bottom - menu height - anchor height`: this anchor makes
        // that the button's top.
        anchor.rect = egui::Rect::from_min_max(
            response.rect.min,
            egui::pos2(
                response.rect.right(),
                screen.bottom().max(response.rect.bottom()),
            ),
        );
    }
    let inner = state.bar_menu(&anchor, contents);
    state.store(ui.ctx(), bar_id);
    egui::InnerResponse::new(inner.map(|inner| inner.inner), response)
}

impl SpacedUi for Ui {
    fn spaced_label(&mut self, text: impl Into<WidgetText>) -> Response {
        self.label(spaced_text(self, text))
    }
    fn spaced_heading(&mut self, text: impl Into<RichText>) -> Response {
        self.spaced_label(text.into().heading())
    }
    fn spaced_small(&mut self, text: impl Into<RichText>) -> Response {
        self.spaced_label(text.into().small())
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn spaced_strong(&mut self, text: impl Into<RichText>) -> Response {
        self.spaced_label(text.into().strong())
    }
    fn spaced_weak(&mut self, text: impl Into<RichText>) -> Response {
        self.spaced_label(text.into().weak())
    }
    fn spaced_colored_label(&mut self, color: Color32, text: impl Into<RichText>) -> Response {
        self.spaced_label(text.into().color(color))
    }
    fn spaced_button(&mut self, text: impl Into<WidgetText>) -> Response {
        noted(self, text, |ui, text| ui.button(text))
    }
    fn spaced_small_button(&mut self, text: impl Into<WidgetText>) -> Response {
        // egui's small buttons have no vertical padding, so scripts whose
        // glyphs reach past the line box (Arabic, Devanagari) hang over the
        // frame. Grow the button by exactly that overhang; Latin is unchanged.
        let text = text.into();
        let label = help_label(self, &text);
        let width = self.available_width() - 2.0 * self.spacing().button_padding.x;
        let galley = spaced_text(self, text).into_galley(self, None, width, egui::TextStyle::Body);
        let overhang = (galley.rect.top() - galley.mesh_bounds.top())
            .max(galley.mesh_bounds.bottom() - galley.rect.bottom())
            .max(0.0);
        let min_height = galley.size().y + 2.0 * overhang.ceil();
        let response = self.add(
            egui::Button::new(WidgetText::Galley(galley))
                .small()
                .min_size(egui::vec2(0.0, min_height)),
        );
        crate::ui_help::label(&response, label);
        response
    }
    fn spaced_selectable_label(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response {
        noted(self, text, |ui, text| ui.selectable_label(selected, text))
    }
    fn spaced_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response {
        noted(self, text, |ui, text| {
            ui.selectable_value(current, value, text)
        })
    }
    fn spaced_checkbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
        noted(self, text, |ui, text| ui.checkbox(checked, text))
    }
    fn spaced_radio_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response {
        noted(self, text, |ui, text| ui.radio_value(current, value, text))
    }
    fn spaced_menu_button<R>(
        &mut self,
        text: impl Into<WidgetText>,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let text = text.into();
        let label = help_label(self, &text);
        let menu = self.menu_button(spaced_text(self, text), contents);
        if label.is_some() {
            // Submenus ignore this state: egui opens those by hover itself.
            let bar_id = self.id();
            let mut state = egui::menu::BarState::load(self.ctx(), bar_id);
            crate::ui_help::drive_menu(&menu.response, &mut state);
            state.store(self.ctx(), bar_id);
            crate::ui_help::label(&menu.response, label);
        }
        menu
    }
    fn solo_menu_button<R>(
        &mut self,
        id_salt: impl std::hash::Hash,
        text: impl Into<WidgetText>,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        solo_menu_button(self, id_salt, text, contents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_buttons_contain_tall_scripts_and_keep_latin_height() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx, &crate::fonts::FontCatalog::bundled());
        let mut sizes = Vec::new();
        for _ in 0..2 {
            sizes.clear();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for text in ["مساعدة الذكاء الاصطناعي", "Settings"] {
                        sizes.push(ui.spaced_small_button(text).rect);
                    }
                    sizes.push(ui.small_button("Settings").rect);
                });
            });
            let arabic = sizes[0];
            let glyphs = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text().starts_with("مساعدة") => {
                        Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .expect("Arabic button text is painted");
            assert!(
                arabic.expand(0.5).contains_rect(glyphs),
                "glyphs {glyphs:?} overhang button {arabic:?}"
            );
        }
        assert_eq!(
            sizes[1].height(),
            sizes[2].height(),
            "Latin small buttons keep egui's height"
        );
    }

    #[test]
    fn tracking_changes_layout_and_hit_bounds_and_inherits_through_children() {
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        for spacing in [-1.0, 0.0, 4.0] {
            set_default_spacing(&ctx, spacing);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    widths.push(ui.spaced_button("Tracking test").rect.width());
                    set_zone_spacing(ui, 2.0);
                    ui.horizontal(|ui| {
                        let WidgetText::RichText(text) = spaced_text(ui, "Inherited") else {
                            panic!("expected rich text");
                        };
                        let galley = WidgetText::from(text).into_galley(
                            ui,
                            None,
                            f32::INFINITY,
                            egui::TextStyle::Body,
                        );
                        assert_eq!(galley.job.sections[0].format.extra_letter_spacing, 2.0);
                    });
                });
            });
        }
        assert!(
            widths[0] < widths[1],
            "negative tracking tightens the button"
        );
        assert!(
            widths[1] < widths[2],
            "positive tracking expands the hit bounds"
        );
    }

    #[test]
    fn solo_menus_open_on_click_only_and_above_buttons_low_on_screen() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut rects = Vec::new();
        let mut opened = Vec::new();
        let mut frame = |events: Vec<egui::Event>| {
            rects.clear();
            opened.clear();
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::TopBottomPanel::bottom("bar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for name in ["One", "Two"] {
                            let mut shown = None;
                            let menu = ui.solo_menu_button(name, name, |ui| {
                                ui.label(format!("{name} contents"));
                                shown = Some(ui.min_rect());
                            });
                            rects.push(menu.response.rect);
                            opened.push(shown);
                        }
                    });
                });
            });
            (rects.clone(), opened.clone())
        };
        let (buttons, _) = frame(Vec::new());
        let press = |pressed| egui::Event::PointerButton {
            pos: buttons[0].center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(buttons[0].center())]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        for _ in 0..3 {
            frame(Vec::new());
        }
        let (_, open) = frame(Vec::new());
        let menu = open[0].expect("a click opens the first menu");
        assert!(
            menu.bottom() <= buttons[0].top(),
            "menu {menu:?} sits above its button {:?}",
            buttons[0]
        );
        // Hovering a sibling with a menu open must not switch menus.
        frame(vec![egui::Event::PointerMoved(buttons[1].center())]);
        let (_, open) = frame(vec![egui::Event::PointerMoved(buttons[1].center())]);
        assert!(open[1].is_none(), "hover alone never opens a menu");
        assert!(open[0].is_some(), "the clicked menu stays open");
    }
}
