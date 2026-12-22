//! What is on screen, for help mode and the guided tour.
//!
//! While either is on, controls note where they were drawn ("marks"). The
//! `ui_text` helpers do this by label for every button, checkbox and menu, so
//! most controls need no code of their own. Controls without a unique label
//! name their topic with [`HelpTopic::help_topic`]; a block of sliders uses
//! [`region`]. The texts live in `src/app/help_topics.rs`. Nothing is
//! recorded, and nothing costs time, while both are off.
use egui::{Context, Id, LayerId, Rect, Response, Ui};

/// How long the pointer may be off a menu that help mode opened.
const MENU_CLOSE_SECONDS: f64 = 0.35;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MarkKey {
    /// An ID from `help_topics::TOPICS`.
    Topic(&'static str),
    /// The control's text as shown, in the current language.
    Label(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub key: MarkKey,
    /// `None` for a [`region`].
    pub widget: Option<Id>,
    pub rect: Rect,
    pub layer: LayerId,
    pub hovered: bool,
    /// The control's own menu while it is open.
    pub menu: Option<Rect>,
}

#[derive(Clone, Default)]
struct Marks {
    pass: u64,
    list: Vec<Mark>,
}

fn active_id() -> Id {
    Id::new("ui-help-active")
}

fn marks_id(ctx: &Context) -> Id {
    Id::new(("ui-help-marks", ctx.viewport_id()))
}

/// Turns recording on or off, and with it `hover_menus`: menus that open when
/// pointed at, so help mode can show what is inside them.
pub(crate) fn set_active(ctx: &Context, active: bool, hover_menus: bool) {
    let value = (active, hover_menus);
    ctx.data_mut(|data| {
        if data
            .get_temp::<(bool, bool)>(active_id())
            .unwrap_or_default()
            != value
        {
            data.insert_temp(active_id(), value);
        }
    });
}

fn state(ctx: &Context) -> (bool, bool) {
    ctx.data(|data| data.get_temp(active_id()))
        .unwrap_or_default()
}

pub(crate) fn active(ctx: &Context) -> bool {
    state(ctx).0
}

/// The marks this window has drawn so far in this frame.
pub(crate) fn marks(ctx: &Context) -> Vec<Mark> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp::<Marks>(marks_id(ctx)))
        .filter(|marks| marks.pass == pass)
        .map(|marks| marks.list)
        .unwrap_or_default()
}

/// The last frame's marks, for tests that look after it ended.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn last_marks(ctx: &Context, id: Id) -> Vec<Mark> {
    if !active(ctx) {
        return Vec::new();
    }
    ctx.data(|data| data.get_temp::<Marks>(id))
        .map(|marks| marks.list)
        .unwrap_or_default()
}

fn push(ctx: &Context, mark: Mark) {
    // Scrolled out of view, or a menu still measuring itself.
    if !mark.rect.is_positive() {
        return;
    }
    let pass = ctx.cumulative_pass_nr();
    let id = marks_id(ctx);
    ctx.data_mut(|data| {
        let marks = data.get_temp_mut_or_default::<Marks>(id);
        if marks.pass != pass {
            marks.pass = pass;
            marks.list.clear();
        }
        let known = mark
            .widget
            .and_then(|_| marks.list.iter_mut().find(|old| old.widget == mark.widget));
        match known {
            // A topic says more than the label noted when it was drawn, and
            // a label more than `drive_menu`'s nameless note.
            Some(old) => {
                let nameless = old.key == MarkKey::Label(String::new());
                if nameless || matches!(mark.key, MarkKey::Topic(_)) {
                    old.key = mark.key;
                }
                old.menu = mark.menu.or(old.menu);
            }
            None => marks.list.push(mark),
        }
    });
}

fn mark(response: &Response, key: MarkKey, menu: Option<Rect>) {
    push(
        &response.ctx,
        Mark {
            key,
            widget: Some(response.id),
            rect: response.interact_rect,
            layer: response.layer_id,
            hovered: response.contains_pointer(),
            menu,
        },
    );
}

/// Notes a control by its visible text. `label` is `None` while help is off.
pub(crate) fn label(response: &Response, label: Option<String>) {
    if let Some(label) = label {
        mark(response, MarkKey::Label(label), None);
    }
}

pub(crate) trait HelpTopic {
    /// Names the help text for this control when its label is not unique
    /// ("+") or it has none (sliders).
    fn help_topic(self, topic: &'static str) -> Self;
}

impl HelpTopic for Response {
    fn help_topic(self, topic: &'static str) -> Self {
        if active(&self.ctx) {
            mark(&self, MarkKey::Topic(topic), None);
        }
        self
    }
}

/// One help text for everything `contents` draws in a vertical layout.
/// Controls inside with their own text keep it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn region<R>(
    ui: &mut Ui,
    topic: &'static str,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    if !active(ui.ctx()) {
        return contents(ui);
    }
    let top = ui.cursor().top();
    let result = contents(ui);
    let drawn = ui.min_rect();
    let rect = Rect::from_min_max(egui::pos2(drawn.left(), top), drawn.max);
    let mark = Mark {
        key: MarkKey::Topic(topic),
        widget: None,
        rect: rect.intersect(ui.clip_rect()),
        layer: ui.layer_id(),
        hovered: ui.rect_contains_pointer(rect),
        menu: None,
    };
    push(ui.ctx(), mark);
    result
}

/// Opens and closes a button's menu by pointing in help mode (clicks are off
/// there), and notes where the open menu is. `state` is the menu's own state.
pub(crate) fn drive_menu(response: &Response, state: &mut egui::menu::BarState) {
    let ctx = &response.ctx;
    let (active, hover_menus) = self::state(ctx);
    if !active {
        return;
    }
    let timer = Id::new(("ui-help-menu-left", ctx.viewport_id()));
    let mine = state.as_ref().is_some_and(|root| root.id == response.id);
    if hover_menus && response.contains_pointer() && response.enabled() && state.is_none() {
        ***state = Some(egui::menu::MenuRoot::new(
            response.rect.left_bottom(),
            response.id,
        ));
        ctx.data_mut(|data| data.remove::<f64>(timer));
        ctx.request_repaint();
        return;
    }
    if !mine {
        return;
    }
    let (rect, inside) = {
        let root = state.as_ref().expect("the open menu is this button's");
        let menu = root.menu_state.read();
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        let inside =
            pointer.is_none_or(|pos| response.rect.contains(pos) || menu.area_contains(pos));
        (menu.rect, inside)
    };
    if rect.is_positive() {
        push(
            ctx,
            Mark {
                key: MarkKey::Label(String::new()),
                widget: Some(response.id),
                rect: response.interact_rect,
                layer: response.layer_id,
                hovered: response.contains_pointer(),
                menu: Some(rect),
            },
        );
    }
    if !hover_menus {
        return;
    }
    let now = ctx.input(|input| input.time);
    if inside {
        ctx.data_mut(|data| data.remove::<f64>(timer));
        return;
    }
    let left = ctx.data_mut(|data| *data.get_temp_mut_or_insert_with(timer, || now));
    if now - left >= MENU_CLOSE_SECONDS {
        ***state = None;
        ctx.data_mut(|data| data.remove::<f64>(timer));
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(
            MENU_CLOSE_SECONDS - (now - left) + 0.02,
        ));
    }
}
