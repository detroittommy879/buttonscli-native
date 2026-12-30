//! The two menus a right-click on a pane opens: a small one left of the mouse
//! with Paste, and the full pane menu on the right.
use super::*;

/// Space between the mouse and the small menu, and between the two menus.
const GAP: f32 = 4.0;

/// Where egui 0.31 keeps the open context menu (`menu::CONTEXT_MENU_ID_STR`).
/// Sharing it keeps `Response::context_menu_opened` true, which is what stops
/// the terminal from taking keys and clicks while a menu is open.
fn context_menu_id() -> egui::Id {
    egui::Id::new("__egui::context_menu")
}

#[derive(Clone, Copy)]
struct Placement {
    /// Where the mouse was right-clicked.
    click: egui::Pos2,
    /// The small menu as last drawn.
    side: egui::Rect,
    /// Whether the full menu goes left of the small one, because the window
    /// ends too soon on the right. Decided once, so a menu that grows (an
    /// opened section) does not jump to the other side.
    full_on_left: Option<bool>,
}

/// `Response::context_menu` with a second, small menu left of the mouse.
/// `side` returns true when something in it was chosen, which closes both.
///
/// egui closes a context menu on any press outside its own rectangle, so a
/// press on the small menu has to be kept from it.
pub(super) fn show_pane_menus(
    response: &egui::Response,
    side: impl FnOnce(&mut egui::Ui) -> bool,
    full: impl FnOnce(&mut egui::Ui),
) {
    let ctx = &response.ctx;
    let place_id = response.id.with("pane-side-menu");
    let mut bar = egui::menu::BarState::load(ctx, context_menu_id());
    let is_open = |bar: &egui::menu::BarState| {
        bar.as_ref()
            .filter(|root| root.id == response.id)
            .map(|root| root.menu_state.clone())
    };

    let known = ctx.data(|data| data.get_temp::<Placement>(place_id));
    let on_side = is_open(&bar).is_some()
        && known.is_some_and(|place| {
            ctx.input(|input| input.pointer.interact_pos())
                .is_some_and(|pos| place.side.contains(pos))
        });
    if !on_side {
        egui::menu::MenuRoot::context_click_interaction(response, &mut bar);
    }

    if let Some(menu) = is_open(&bar) {
        let rect = menu.read().rect;
        // A menu that was just created has no size yet, only the click.
        let mut place = match known {
            Some(place) if rect.size() != Vec2::ZERO => place,
            _ => Placement {
                click: rect.min,
                side: egui::Rect::from_min_size(rect.min, Vec2::ZERO),
                full_on_left: None,
            },
        };
        let shown = egui::Area::new(place_id)
            .kind(egui::UiKind::Menu)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_CENTER)
            .fixed_pos(place.click - egui::vec2(GAP, 0.0))
            .sense(egui::Sense::hover())
            .show(ctx, |ui| {
                // The frameless buttons of egui's own menus.
                let visuals = &mut ui.style_mut().visuals.widgets;
                visuals.active.bg_stroke = Stroke::NONE;
                visuals.hovered.bg_stroke = Stroke::NONE;
                visuals.inactive.weak_bg_fill = Color32::TRANSPARENT;
                visuals.inactive.bg_stroke = Stroke::NONE;
                egui::Frame::menu(ui.style())
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), side)
                            .inner
                    })
                    .inner
            });
        place.side = shown.response.rect;
        if shown.inner {
            **bar = None;
        } else if rect.size() != Vec2::ZERO {
            let screen = ctx.screen_rect();
            let right = place.click.x.max(place.side.right() + GAP);
            let left = place.side.left() - GAP - rect.width();
            let on_left = *place
                .full_on_left
                .get_or_insert(right + rect.width() > screen.right() && left >= screen.left());
            let min = egui::pos2(if on_left { left } else { right }, place.click.y);
            // egui draws the menu here and keeps it inside the window.
            menu.write().rect = egui::Rect::from_min_size(min, rect.size());
        }
        ctx.data_mut(|data| data.insert_temp(place_id, place));
    }

    bar.show(response, full);
    bar.store(ctx, context_menu_id());
}

/// The small menu's contents: true when Paste was clicked.
pub(super) fn paste_menu(ui: &mut egui::Ui, locale: &str) -> bool {
    // An easier target than a row of the full menu.
    ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);
    ui.spaced_button(crate::i18n::literal(locale, "Paste"))
        .clicked()
}
