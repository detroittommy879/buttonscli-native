//! Help mode and the tour, driven through the real main window.
use super::*;

const SIZE: Vec2 = Vec2::new(1500.0, 900.0);

struct Window {
    ctx: egui::Context,
    app: ButtonsApp,
    time: f64,
    base: std::path::PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Window {
    fn new(label: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "buttonscli-help-{label}-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(base.join("native")),
            base.join("legacy"),
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut app = ButtonsApp::empty(Preferences::default());
        app.locale = "en".into();
        app.native_store = Some(store);
        app.show_localization_onboarding = false;
        fonts::install(&ctx, &app.font_catalog);
        app.apply_style(&ctx);
        for _ in 0..2 {
            app.open_tab_with_profile(ctx.clone(), crate::assistant::virtual_terminal::PROFILE_ID);
        }
        let mut window = Self {
            ctx,
            app,
            time: 1.0,
            base,
        };
        window.settle();
        window
    }

    /// One frame of the main window, input filter included. Returns the
    /// texts drawn.
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        self.time += 0.1;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        app.filter_help_input(&mut input);
        let output = self.ctx.run(input, |ctx| {
            app.begin_help(ctx);
            app.shortcuts(ctx);
            app.top_menu(ctx);
            app.tab_bar(ctx);
            app.preset_bar(ctx);
            app.status_bar(ctx);
            app.sidebar(ctx);
            let mut area = None;
            egui::CentralPanel::default().show(ctx, |ui| {
                area = Some(ui.max_rect());
                app.terminal_workspace(ui, ctx);
            });
            app.localization_onboarding(ctx);
            app.help_overlay(ctx, area);
        });
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    fn settle(&mut self) -> Vec<String> {
        for _ in 0..5 {
            self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }

    fn point(&mut self, pos: Pos2) -> Vec<String> {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.settle()
    }

    fn click(&mut self, pos: Pos2) -> Vec<String> {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.settle()
    }

    fn key(&mut self, key: egui::Key) -> Vec<String> {
        self.frame(vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        self.settle()
    }

    fn marks(&self) -> Vec<Mark> {
        // The frame is over: marks still belong to the last pass.
        let id = Id::new(("ui-help-marks", egui::ViewportId::ROOT));
        ui_help::last_marks(&self.ctx, id)
    }

    /// Where the control with this topic was drawn.
    fn control(&self, topic: &str) -> Rect {
        self.marks()
            .iter()
            .find(|mark| {
                mark.widget.is_some()
                    && self
                        .app
                        .topic_of(mark, Place::Main)
                        .is_some_and(|found| found.id == topic)
            })
            .unwrap_or_else(|| panic!("{topic} is not on screen"))
            .rect
    }
}

fn shows(texts: &[String], id: &str) -> bool {
    let what = help_topics::topic(id).unwrap().what;
    texts.iter().any(|text| text == what)
}

/// All UI code except the help list itself and tests of it.
fn ui_source() -> String {
    fn read(folder: &std::path::Path, all: &mut String) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                read(&path, all);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && !["help_topics.rs", "help_tests.rs"]
                    .contains(&path.file_name().unwrap().to_str().unwrap())
            {
                all.push_str(&std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut all = String::new();
    read(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut all,
    );
    all
}

#[test]
fn help_texts_match_the_ui() {
    let source = ui_source();
    let mut problems = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for topic in help_topics::TOPICS {
        if !ids.insert(topic.id) {
            problems.push(format!("the topic ID \"{}\" is used twice", topic.id));
        }
        for label in topic.labels {
            if !source.contains(&format!("\"{label}\"")) {
                problems.push(format!(
                    "\"{label}\" (topic \"{}\") is no longer a label in the UI",
                    topic.id
                ));
            }
        }
        if topic.labels.is_empty() && !source.contains(&format!("\"{}\"", topic.id)) {
            problems.push(format!(
                "nothing in the UI uses the topic \"{}\": remove it, or give it a label",
                topic.id
            ));
        }
    }
    for call in [".help_topic(\"", "ui_help::region(ui, \""] {
        for rest in source.split(call).skip(1) {
            let id = rest.split('"').next().unwrap();
            if id != "id" && help_topics::topic(id).is_none() {
                problems.push(format!("the UI names a topic \"{id}\" that has no text"));
            }
        }
    }
    for id in help_topics::TOUR.iter().chain(&AREAS) {
        if help_topics::topic(id).is_none() {
            problems.push(format!("the tour or an area needs a topic \"{id}\""));
        }
    }
    assert!(
        problems.is_empty(),
        "Update src/app/help_topics.rs:\n{}",
        problems.join("\n")
    );
}

/// A new button in the bars or the Look menu needs a text.
#[test]
fn every_main_window_control_has_help() {
    let mut window = Window::new("complete");
    window.app.set_help_mode(&window.ctx.clone(), true);
    window.settle();
    let look = window.control("look");
    window.point(look.center());
    let marks = window.marks();
    // Controls in a section have the section's text and their own tooltip.
    let sections: Vec<Rect> = marks
        .iter()
        .filter(|mark| mark.widget.is_none())
        .map(|mark| mark.rect.expand(1.0))
        .collect();
    let mut missing: Vec<String> = marks
        .iter()
        .filter(|mark| window.app.topic_of(mark, Place::Main).is_none())
        .filter(|mark| !sections.iter().any(|rect| rect.contains_rect(mark.rect)))
        .map(|mark| format!("{:?}", mark.key))
        .collect();
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "Add these labels to src/app/help_topics.rs, or name a topic with \
         .help_topic(\"id\"): {missing:#?}"
    );
}

#[test]
fn pointing_explains_opens_menus_and_never_clicks() {
    let mut window = Window::new("pointing");
    let ctx = window.ctx.clone();
    let texts = window.point(egui::pos2(700.0, 400.0));
    assert!(!shows(&texts, "terminal"), "help is off by default");
    assert!(window.marks().is_empty(), "nothing is recorded while off");
    let panes = window.app.pane_rects.clone();

    window.app.set_help_mode(&ctx, true);
    let texts = window.point(egui::pos2(700.0, 400.0));
    assert!(shows(&texts, "terminal"));
    assert_eq!(panes, window.app.pane_rects, "help resized the terminals");

    // A click on a button explains it and does nothing else.
    let random = window.control("random-theme");
    let theme = window.app.preferences.theme_id.clone();
    let texts = window.click(random.center());
    assert!(shows(&texts, "random-theme"), "{texts:?}");
    assert_eq!(theme, window.app.preferences.theme_id, "the click acted");

    // Look opens by itself, and what is inside is explained too.
    let look = window.control("look");
    let texts = window.point(look.center());
    assert!(shows(&texts, "look"));
    let calm = window.control("calm");
    let texts = window.point(calm.center());
    assert!(shows(&texts, "calm"), "{texts:?}");
    let calm_mode = window.app.preferences.calm_mode;
    window.click(calm.center());
    assert_eq!(calm_mode, window.app.preferences.calm_mode);
    // The sliders of a section share its text.
    let shuffle = window
        .marks()
        .iter()
        .find(|mark| mark.key == MarkKey::Topic("shuffle"))
        .expect("the Shuffle section")
        .rect;
    let texts = window.point(shuffle.left_bottom() + egui::vec2(12.0, -4.0));
    assert!(shows(&texts, "shuffle"), "{texts:?}");

    // Moving away closes the menu; a menu-bar menu opens the same way.
    let texts = window.point(egui::pos2(1200.0, 300.0));
    assert!(shows(&texts, "terminal"), "{texts:?}");
    assert!(
        !window
            .marks()
            .iter()
            .any(|mark| mark.key == MarkKey::Label("Calm effects".into())),
        "the Look menu stayed open"
    );
    let file = window.control("menu-file");
    window.point(file.center());
    window.control("quit");

    // Esc leaves, and clicks work again.
    window.point(egui::pos2(700.0, 400.0));
    window.key(egui::Key::Escape);
    assert!(!window.app.help.on);
    window.click(random.center());
    assert_ne!(theme, window.app.preferences.theme_id);
}

#[test]
fn the_help_switch_and_settings_stay_clickable() {
    let mut window = Window::new("switch");
    let ctx = window.ctx.clone();
    window.app.set_help_mode(&ctx, true);
    window.settle();
    let switch = window.control("help-mode");
    window.click(switch.center());
    assert!(!window.app.help.on, "the switch turns help mode off");
    window.click(switch.center());
    assert!(window.app.help.on, "and on");
    let settings = window.control("settings");
    window.click(settings.center());
    assert!(window.app.show_settings, "Settings opens to look around in");
}

#[test]
fn the_tour_visits_every_visible_stop_and_blocks_the_window() {
    let mut window = Window::new("tour");
    let ctx = window.ctx.clone();
    let panes = window.app.pane_rects.clone();
    window.app.start_tour(&ctx);
    let mut seen = Vec::new();
    let mut texts = window.settle();
    while let Some(id) = window.app.help.tour {
        assert!(shows(&texts, id), "{id} has no card: {texts:?}");
        seen.push(id);
        texts = window.key(egui::Key::ArrowRight);
    }
    assert_eq!(seen, help_topics::TOUR);
    assert_eq!(
        panes, window.app.pane_rects,
        "the tour resized the terminals"
    );

    // Without the left panel its stop is skipped, both ways.
    window.app.preferences.show_sidebar = false;
    window.app.start_tour(&ctx);
    window.settle();
    while window.app.help.tour != Some("new-tab") {
        window.key(egui::Key::ArrowRight);
    }
    window.key(egui::Key::ArrowRight);
    assert_eq!(window.app.help.tour, Some("look"));
    window.key(egui::Key::ArrowLeft);
    assert_eq!(window.app.help.tour, Some("new-tab"));

    // Nothing behind the tour can be clicked.
    let theme = window.app.preferences.theme_id.clone();
    let random = window.control("random-theme");
    window.click(random.center());
    assert_eq!(theme, window.app.preferences.theme_id);
    window.key(egui::Key::Escape);
    assert!(!window.app.help.touring());
}

#[test]
fn the_first_run_ends_in_the_tour() {
    let mut window = Window::new("first-run");
    window.app.show_localization_onboarding = true;
    window.settle();
    assert!(!window.app.help.touring());
    let ctx = window.ctx.clone();
    window
        .app
        .finish_first_run(&ctx, looks::LookPreset::Moderate);
    let texts = window.settle();
    assert_eq!(window.app.help.tour, Some("welcome"));
    assert!(shows(&texts, "welcome"));
}

#[test]
fn cards_stay_on_screen_and_off_what_they_explain() {
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let size = egui::vec2(360.0, 170.0);
    let rect = |x, y, w, h| Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    for target in [
        rect(4.0, 4.0, 60.0, 24.0),
        rect(1130.0, 4.0, 66.0, 24.0),
        rect(0.0, 30.0, 1200.0, 40.0),
        rect(0.0, 70.0, 220.0, 690.0),
        rect(1100.0, 765.0, 90.0, 30.0),
        rect(500.0, 380.0, 80.0, 30.0),
    ] {
        let card = Rect::from_min_size(place_card(screen, target, None, size, None), size);
        assert!(screen.contains_rect(card), "{target:?}: {card:?}");
        assert!(!card.intersects(target), "{target:?}: {card:?}");
    }
    let menu = rect(900.0, 200.0, 280.0, 560.0);
    let item = rect(910.0, 300.0, 200.0, 24.0);
    let card = Rect::from_min_size(place_card(screen, item, Some(menu), size, None), size);
    assert!(screen.contains_rect(card) && !card.intersects(menu));
    // A whole pane: inside it, away from the pointer.
    let pane = rect(0.0, 60.0, 1200.0, 700.0);
    let pointer = egui::pos2(600.0, 650.0);
    let card = Rect::from_min_size(place_card(screen, pane, None, size, Some(pointer)), size);
    assert!(pane.contains_rect(card) && !card.contains(pointer));
}

/// Help mode left on must cost nothing while the pointer rests.
#[test]
fn a_resting_pointer_draws_no_frames() {
    let mut window = Window::new("idle");
    let ctx = window.ctx.clone();
    for pos in [
        egui::pos2(700.0, 885.0),
        egui::pos2(700.0, 400.0),
        egui::pos2(60.0, 200.0),
    ] {
        window.app.set_help_mode(&ctx, false);
        window.point(pos);
        for _ in 0..60 {
            window.frame(Vec::new());
        }
        let plain = ctx.repaint_causes();
        window.app.set_help_mode(&ctx, true);
        for _ in 0..60 {
            window.frame(Vec::new());
        }
        let help = ctx.repaint_causes();
        assert_eq!(format!("{plain:?}"), format!("{help:?}"), "at {pos:?}");
    }
}
