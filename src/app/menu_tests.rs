//! Menus of the main window, driven with real mouse events.
use super::*;

const SIZE: Vec2 = Vec2::new(1900.0, 1300.0);

struct Window {
    ctx: egui::Context,
    app: ButtonsApp,
    time: f64,
    /// Visible texts of the last frame.
    texts: Vec<(String, egui::Rect)>,
}

impl Window {
    /// Two panes side by side, drawn by the real main-window code.
    fn new() -> Self {
        let ctx = egui::Context::default();
        let mut app = ButtonsApp::empty(Preferences::default());
        app.locale = "en".into();
        app.show_localization_onboarding = false;
        fonts::install(&ctx, &app.font_catalog);
        app.apply_style(&ctx);
        for _ in 0..2 {
            app.open_tab_with_profile(ctx.clone(), crate::assistant::virtual_terminal::PROFILE_ID);
        }
        app.pane_layout = PaneLayout::Columns;
        app.visible_panes = vec![0, 1];
        let mut window = Self {
            ctx,
            app,
            time: 1.0,
            texts: Vec::new(),
        };
        window.settle();
        window
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let output = self.ctx.run(input, |ctx| {
            app.shortcuts(ctx);
            app.top_menu(ctx);
            app.tab_bar(ctx);
            app.status_bar(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.terminal_workspace(ui, ctx));
        });
        self.texts = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    shape
                        .clip_rect
                        .contains(rect.center())
                        .then(|| (text.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect();
    }

    fn settle(&mut self) {
        for _ in 0..6 {
            self.frame(Vec::new());
        }
    }

    /// The last (topmost) visible text that reads `label`.
    fn find(&self, label: &str) -> Option<egui::Rect> {
        self.texts
            .iter()
            .rev()
            .find(|(text, _)| text == label)
            .map(|(_, rect)| *rect)
    }

    fn press(&mut self, pos: egui::Pos2, button: egui::PointerButton) {
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
        self.settle();
    }

    fn click(&mut self, label: &str) {
        let rect = self.find(label).unwrap_or_else(|| {
            let texts: Vec<_> = self.texts.iter().map(|(text, _)| text).collect();
            panic!("{label:?} is not on screen: {texts:?}")
        });
        self.press(rect.center(), egui::PointerButton::Primary);
    }

    /// Turns the wheel over `over` until `label` is in view.
    fn reveal(&mut self, label: &str, over: egui::Pos2) {
        for direction in [-1.0, 1.0] {
            for _ in 0..60 {
                if self.find(label).is_some() {
                    return;
                }
                self.frame(vec![
                    egui::Event::PointerMoved(over),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, 60.0 * direction),
                        modifiers: Default::default(),
                    },
                ]);
                self.settle();
            }
        }
    }

    fn escape(&mut self) {
        self.frame(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        self.settle();
    }

    fn pane_center(&self, index: usize) -> egui::Pos2 {
        self.app.pane_rects[&self.app.tabs[index].id].center()
    }

    fn right_click_pane(&mut self, index: usize) {
        let pos = self.pane_center(index);
        self.press(pos, egui::PointerButton::Secondary);
    }

    fn pane_family(&self, index: usize) -> String {
        self.app
            .font_for_pane(self.app.tabs[index].id)
            .zone
            .family
            .clone()
    }
}

/// Every family in the pane menu's font list must reach that pane, and only
/// that pane. The list used to be a popup over the menu: a click on a name
/// that lay outside the menu's own rectangle counted as clicking away, so
/// the menu closed and the font did not change.
#[test]
fn every_font_in_the_pane_menu_changes_that_pane_only() {
    let mut window = Window::new();
    let families = window.app.font_catalog.family_names(true);
    let other = window.pane_family(0);
    let mut dead = Vec::new();
    for family in &families {
        let current = window.pane_family(1);
        if &current == family {
            continue;
        }
        window.escape();
        window.right_click_pane(1);
        let menu = window.pane_center(1) + egui::vec2(60.0, 60.0);
        window.reveal("Terminal font", menu);
        if window.find("Use theme / default font").is_none()
            && window.find("This terminal").is_none()
        {
            window.click("Terminal font");
        }
        window.reveal("This terminal", menu);
        window.reveal(&current, menu);
        if window.find(family).is_none() {
            window.click(&current);
        }
        // The list opens right below the button that names the current font.
        let button = window
            .texts
            .iter()
            .find(|(text, _)| text == &current)
            .map_or(menu, |(_, rect)| rect.center());
        let list = button + egui::vec2(0.0, 60.0);
        window.reveal(family, list);
        window.click(family);
        if &window.pane_family(1) != family {
            dead.push(family.clone());
        }
        assert_eq!(window.pane_family(0), other, "{family} hit the other pane");
    }
    assert!(
        dead.is_empty(),
        "{} of {} fonts did nothing: {dead:#?}",
        dead.len(),
        families.len()
    );
}

/// The same fault in the Look menu: Shuffle's "From" list.
#[test]
fn lists_inside_the_look_menu_can_be_picked_from() {
    use crate::settings::ShufflePool;
    let mut window = Window::new();
    for pool in ShufflePool::ALL {
        window.escape();
        if window.app.preferences.shuffle.pool == pool {
            continue;
        }
        window.click("◐ Look");
        if window.find(pool.label()).is_none() {
            let now = window.app.preferences.shuffle.pool.label();
            window.click(now);
        }
        window.click(pool.label());
        assert_eq!(window.app.preferences.shuffle.pool, pool);
    }
}

/// The status bar's Shuffle button takes one step, like Look → Shuffle → Next.
#[test]
fn the_shuffle_button_changes_to_a_theme_with_a_shader() {
    let mut window = Window::new();
    assert!(!window.app.preferences.shuffle.enabled);
    assert_eq!(window.app.preferences.shuffle.fade_seconds, 1.5);
    let before = window.app.preferences.theme_id.clone();
    window.click("Shuffle");
    let after = window.app.preferences.theme_id.clone();
    assert_ne!(before, after);
    let theme = window.app.themes.all().iter().find(|t| t.id == after);
    assert!(theme.unwrap().effects.shader_background.is_some());
    assert!(!window.app.preferences.shuffle.enabled, "only one step");
    assert_eq!(
        window.app.undo_look_change().as_deref(),
        Some(format!("shuffle {after}").as_str())
    );
    assert_eq!(window.app.preferences.theme_id, before);
}

/// A popup whose owner is gone must not keep keys from the terminal.
#[test]
fn a_popup_nobody_draws_does_not_block_typing() {
    let mut window = Window::new();
    window
        .ctx
        .memory_mut(|memory| memory.open_popup(egui::Id::new("gone")));
    window.settle();
    assert!(!window.ctx.memory(|memory| memory.any_popup_open()));
}

/// Right-click copies a selection once; the next right-click opens the menu.
#[test]
fn right_click_opens_the_menu_again_after_copying() {
    let mut window = Window::new();
    assert!(window.app.preferences.right_click_copies_selection);
    window.app.tabs[1].backend.select_all();
    window.settle();
    window.right_click_pane(1);
    assert!(window.find("Close terminal").is_none(), "it copied");
    window.right_click_pane(1);
    assert!(window.find("Close terminal").is_some());
}

/// The Classic effects switch says so when it cannot change anything.
#[test]
fn the_classic_effects_switch_explains_when_it_does_nothing() {
    const NOTE: &str = "No theme on screen has these, so this changes nothing right now.";
    let mut window = Window::new();
    window.click("◐ Look");
    window.reveal(NOTE, egui::Pos2::ZERO);
    assert!(window.find(NOTE).is_some());
    let classic = |theme: &&ThemeDefinition| {
        theme.effects.scanlines_strength > 0.0 && !theme.effects.master_disabled
    };
    let all = window.app.themes.all().len();
    let with: Vec<_> = window.app.themes.all().iter().filter(classic).collect();
    println!("{} of {all} themes have scanlines", with.len());
    let id = with[0].id.clone();
    window.app.set_theme_for_tab(1, &id);
    window.settle();
    assert!(window.find(NOTE).is_none(), "{id} has scanlines");
}

/// Every entry shows without scrolling when the window has room.
#[test]
fn the_pane_menu_shows_all_its_entries() {
    let mut window = Window::new();
    window.right_click_pane(1);
    for entry in [
        "Copy selection",
        "Close terminal",
        "Shader",
        "Terminal font",
    ] {
        assert!(window.find(entry).is_some(), "{entry} is cut off");
    }
    window.click("Terminal font");
    assert!(window.find("Use theme / default font").is_some());
}

impl Window {
    /// Both "Paste" entries, left one first.
    fn pastes(&self) -> Vec<egui::Rect> {
        let mut found: Vec<_> = self
            .texts
            .iter()
            .filter(|(text, _)| text == "Paste")
            .map(|(_, rect)| *rect)
            .collect();
        found.sort_by(|a, b| a.left().total_cmp(&b.left()));
        found
    }

    fn pane_menu_open(&self) -> bool {
        self.find("Copy selection").is_some()
    }
}

/// Paste sits just left of the mouse, level with it, and the full menu stays
/// on the right. A click on it pastes into the pane that was right-clicked.
#[test]
fn right_click_opens_a_small_paste_menu_left_of_the_mouse() {
    let mut window = Window::new();
    let mouse = window.pane_center(1);
    window.right_click_pane(1);
    let pastes = window.pastes();
    assert_eq!(pastes.len(), 2, "one in each menu");
    assert!(pastes[0].right() < mouse.x && mouse.x - pastes[0].right() < 40.0);
    assert!(pastes[0].y_range().contains(mouse.y));
    assert!(window.find("Copy selection").unwrap().left() > mouse.x);

    // The button goes down and up in different frames, as with a real mouse.
    window.press(pastes[0].center(), egui::PointerButton::Primary);
    assert!(!window.pane_menu_open(), "choosing closes both menus");
    assert!(window.pastes().is_empty());
    assert_eq!(
        window.app.pending_menu_paste.map(|(id, _)| id),
        Some(window.app.tabs[1].id),
        "the paste is for the pane under the mouse"
    );
}

/// The full menu still works beside the small one, and both close together.
#[test]
fn both_pane_menus_close_together() {
    let mut window = Window::new();
    window.right_click_pane(1);
    window.escape();
    assert!(!window.pane_menu_open() && window.pastes().is_empty());

    // A click elsewhere, and a right-click on the other pane.
    window.right_click_pane(1);
    window.press(
        window.pane_center(1) - egui::vec2(300.0, 0.0),
        egui::PointerButton::Primary,
    );
    assert!(!window.pane_menu_open() && window.pastes().is_empty());
    window.right_click_pane(1);
    window.right_click_pane(0);
    assert_eq!(window.pastes().len(), 2, "only the new pane's menus");
    assert!(window.pastes()[0].right() < window.pane_center(0).x);

    // Paste in the full menu is still there.
    window.press(window.pastes()[1].center(), egui::PointerButton::Primary);
    assert!(!window.pane_menu_open());
    assert_eq!(
        window.app.pending_menu_paste.map(|(id, _)| id),
        Some(window.app.tabs[0].id)
    );
}

/// At the window's edges the menus move apart instead of overlapping.
#[test]
fn pane_menus_do_not_overlap_at_the_window_edges() {
    let mut window = Window::new();
    let right = window.app.pane_rects[&window.app.tabs[1].id];
    let left = window.app.pane_rects[&window.app.tabs[0].id];
    for (index, mouse) in [
        (1, right.right_center() - egui::vec2(20.0, 0.0)),
        (1, right.right_bottom() - egui::vec2(20.0, 20.0)),
        (0, left.left_center() + egui::vec2(12.0, 0.0)),
        (0, left.left_bottom() + egui::vec2(12.0, -12.0)),
    ] {
        window.escape();
        window.press(mouse, egui::PointerButton::Secondary);
        let pastes = window.pastes();
        assert_eq!(pastes.len(), 2, "at {mouse:?}");
        let copy = window.find("Copy selection").expect("full menu");
        let side = *pastes
            .iter()
            .find(|rect| (rect.left() - copy.left()).abs() > 1.0)
            .expect("small menu");
        assert!(
            side.right() < copy.left() || copy.right() < side.left(),
            "{side:?} overlaps {copy:?} at {mouse:?}"
        );
        assert!((side.center().y - mouse.y).abs() < 40.0, "at {mouse:?}");
        window.press(side.center(), egui::PointerButton::Primary);
        assert_eq!(
            window.app.pending_menu_paste.take().map(|(id, _)| id),
            Some(window.app.tabs[index].id),
            "at {mouse:?}"
        );
    }
}

/// Folders in the shader and bundle menus: a click filters the list and leaves
/// the menu open; a pick applies.
#[test]
fn shader_and_bundle_menus_sort_into_folders() {
    let mut window = Window::new();
    // Editing one pane's shader keeps its draft in a profile.
    let base = std::env::temp_dir().join(format!("buttonscli-folders-{:032x}", fastrand::u128(..)));
    window.app.native_store = Some(
        NativeStore::open(
            crate::storage::paths::NativeDataRoot(base.join("native")),
            base.join("legacy"),
        )
        .unwrap(),
    );
    let starting = |window: &Window, text: &str| {
        let found = window
            .texts
            .iter()
            .find(|(label, _)| label.starts_with(text))
            .map(|(label, _)| label.clone());
        found.unwrap_or_else(|| panic!("{text} is not on screen"))
    };
    window.click("◆ Bundles");
    let folder = starting(&window, "Holidays ");
    window.click(&folder);
    assert!(window.find("◆ Quiet Hours / Rain").is_none());
    assert!(window.find("◆ Cozy Seasons / Jewish holidays").is_some());
    window.click("◆ Cozy Seasons / Christmas");
    let first = window.app.themes.get("fireside-stockings").id.clone();
    let looks: Vec<_> = window.app.theme_overrides.values().cloned().collect();
    assert!(looks.contains(&first), "{looks:?}");

    window.click("✦ Shader");
    window.click("Use a shader");
    let folder = starting(&window, "Weather ");
    window.click(&folder);
    assert!(window.find("◆ After the Rain").is_some());
    assert!(window.find("◆ Counting Sheep").is_none());
    window.click("◆ After the Rain");
    let id = window.app.tabs[window.app.focused].id;
    let shader = window.app.terminal_presentation_for(id).effects;
    let name = shader.shader_background.unwrap().custom.unwrap().name;
    assert_eq!(name, "After the Rain");
    let _ = std::fs::remove_dir_all(base);
}
