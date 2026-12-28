//! Help → Send Feedback, and "Report" on AI answers: one form in its own
//! window, so it also opens in front of the AI Help window. Nothing leaves
//! the PC before Send; the form shows what will go (`src/feedback.rs`).
use super::*;
use crate::feedback::{
    self, AiReport, FeedbackCategory, FeedbackError, FeedbackEvent, FeedbackSubmission,
    ReportReason,
};
use crate::i18n;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FeedbackStatus {
    Sent,
    /// The receiver has had enough messages for now.
    TooMany,
    Failed,
}

pub(super) struct FeedbackForm {
    show: bool,
    category: FeedbackCategory,
    message: String,
    contact: String,
    report: Option<AiReport>,
    busy: bool,
    generation: u64,
    status: Option<FeedbackStatus>,
    tx: Sender<FeedbackEvent>,
    rx: Receiver<FeedbackEvent>,
}

impl Default for FeedbackForm {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            show: false,
            category: FeedbackCategory::FeatureRequest,
            message: String::new(),
            contact: String::new(),
            report: None,
            busy: false,
            generation: 0,
            status: None,
            tx,
            rx,
        }
    }
}

impl FeedbackForm {
    /// General feedback. A draft that is already there stays.
    pub(super) fn open(&mut self) {
        self.show = true;
        self.status = None;
        if self.category == FeedbackCategory::AiAnswer && !self.busy {
            self.category = FeedbackCategory::FeatureRequest;
            self.report = None;
        }
    }

    /// A report about an AI answer; `None` when the person describes it.
    pub(super) fn report_ai(&mut self, report: Option<AiReport>) {
        self.show = true;
        if self.busy {
            return;
        }
        self.status = None;
        self.category = FeedbackCategory::AiAnswer;
        self.report = Some(report.unwrap_or_default());
    }

    fn clear(&mut self) {
        self.message.clear();
        self.contact.clear();
        self.report = None;
        self.category = FeedbackCategory::FeatureRequest;
    }

    fn submission(&self, locale: &str) -> FeedbackSubmission {
        FeedbackSubmission {
            category: self.category,
            message: self.message.clone(),
            contact: self.contact.clone(),
            locale: locale.to_owned(),
            report: self.report.clone(),
        }
    }

    fn take_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            if event.generation != self.generation {
                continue;
            }
            changed = true;
            self.busy = false;
            self.status = Some(match event.result {
                Ok(_receipt) => {
                    self.clear();
                    FeedbackStatus::Sent
                }
                Err(FeedbackError::Http(429)) => FeedbackStatus::TooMany,
                Err(error) => {
                    log::warn!("feedback not sent: {error}");
                    FeedbackStatus::Failed
                }
            });
        }
        changed
    }

    fn submit(&mut self, locale: &str, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        self.generation = self.generation.wrapping_add(1).max(1);
        let generation = self.generation;
        let submission = self.submission(locale);
        let sender = self.tx.clone();
        let ctx = ctx.clone();
        self.busy = true;
        self.status = None;
        let spawned = std::thread::Builder::new()
            .name("buttonscli-feedback-submit".into())
            .spawn(move || {
                let result = feedback::submit_feedback(&submission);
                let _ = sender.send(FeedbackEvent { generation, result });
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            });
        if spawned.is_err() {
            self.busy = false;
            self.status = Some(FeedbackStatus::Failed);
        }
    }

    /// Draws the form. Returns whether to send, and whether to close.
    fn ui(&mut self, ui: &mut egui::Ui, locale: &str) -> (bool, bool) {
        let say = |english| i18n::literal(locale, english);
        let (mut send, mut close) = (false, false);
        if self.status == Some(FeedbackStatus::Sent) {
            ui.spaced_heading(say(i18n::key("Sent. Thank you!")));
            ui.add_space(10.0);
            close = ui.spaced_button(say(i18n::key("Close"))).clicked();
            return (false, close);
        }
        egui::TopBottomPanel::bottom("feedback-buttons")
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                top: 10,
                ..Default::default()
            }))
            .resizable(false)
            .show_inside(ui, |ui| {
                let problem = match self.status {
                    Some(FeedbackStatus::TooMany) => Some(i18n::key(
                        "Too many messages right now. Your text is still here; try again later.",
                    )),
                    Some(FeedbackStatus::Failed) => Some(i18n::key(
                        "Could not send it. Your text is still here; try again later.",
                    )),
                    _ => None,
                };
                if let Some(problem) = problem {
                    ui.spaced_colored_label(ui.visuals().error_fg_color, say(problem));
                    ui.add_space(6.0);
                }
                wrapping_row(ui, |ui| {
                    let ready = !self.busy && self.submission(locale).can_send();
                    send = ui
                        .add_enabled(ready, crate::ui_text::button(ui, say(i18n::key("Send"))))
                        .clicked();
                    close = ui
                        .add_enabled(
                            !self.busy,
                            crate::ui_text::button(ui, say(i18n::key("Cancel"))),
                        )
                        .clicked();
                    if self.busy {
                        ui.spinner();
                    }
                });
            });
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled_ui(!self.busy, |ui| self.fields(ui, locale));
            });
        (send, close)
    }

    fn fields(&mut self, ui: &mut egui::Ui, locale: &str) {
        let say = |english| i18n::literal(locale, english);
        let ai = self.category == FeedbackCategory::AiAnswer;
        ui.spaced_heading(say(if ai {
            i18n::key("Report a bad AI answer")
        } else {
            i18n::key("Send Feedback")
        }));
        ui.spaced_weak(say(if ai {
            i18n::key("Goes to the developer of ButtonsCLI: what you tick or write here, the AI model's name, your app version, system and language. No terminal text, commands or files.")
        } else {
            i18n::key("Goes to the developer of ButtonsCLI: what you write here, your app version, system and language. No terminal text, commands or files.")
        }));
        ui.add_space(8.0);
        ui.spaced_label(say(i18n::key("Category")));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("native-feedback-category")
                .selected_text(crate::ui_text::spaced_text(ui, say(self.category.label())))
                .show_ui(ui, |ui| {
                    for category in FeedbackCategory::ALL {
                        ui.spaced_selectable_value(
                            &mut self.category,
                            category,
                            say(category.label()),
                        );
                    }
                });
        });
        ui.add_space(8.0);
        if self.category == FeedbackCategory::AiAnswer {
            let report = self.report.get_or_insert_with(AiReport::default);
            ui.spaced_label(say(i18n::key("What is wrong with it?")));
            wrapping_row(ui, |ui| {
                for reason in ReportReason::ALL {
                    ui.spaced_selectable_value(&mut report.reason, reason, say(reason.label()));
                }
            });
            ui.add_space(8.0);
            for (id, label, text, include) in [
                (
                    "feedback-answer",
                    i18n::key("Include the AI answer"),
                    &report.answer,
                    &mut report.include_answer,
                ),
                (
                    "feedback-question",
                    i18n::key("Include my question"),
                    &report.question,
                    &mut report.include_question,
                ),
            ] {
                if text.is_empty() {
                    continue;
                }
                ui.spaced_checkbox(include, say(label));
                if *include {
                    shown_text(ui, id, text);
                }
            }
            ui.add_space(8.0);
        }
        ui.spaced_label(say(
            if self.report.as_ref().is_some_and(|r| !r.answer.is_empty())
                && self.category == FeedbackCategory::AiAnswer
            {
                i18n::key("Anything to add? (optional)")
            } else {
                i18n::key("Message")
            },
        ));
        let message = ui.add(
            egui::TextEdit::multiline(&mut self.message)
                .id_salt("feedback-message")
                .desired_rows(6)
                .char_limit(2_000)
                .desired_width(f32::INFINITY),
        );
        if message.changed() {
            self.status = None;
        }
        // Only when masking changed something: else it repeats the field above.
        let masked = feedback::redacted_message(&self.message);
        if masked != self.message.trim() {
            ui.add_space(6.0);
            ui.spaced_label(say(i18n::key(
                "This looked like a password or key, so it is hidden before sending:",
            )));
            shown_text(ui, "feedback-masked", &masked);
        }
        ui.add_space(8.0);
        ui.spaced_label(say(i18n::key("Optional reply email")));
        ui.add(
            egui::TextEdit::singleline(&mut self.contact)
                .id_salt("feedback-contact")
                .char_limit(160)
                .desired_width(f32::INFINITY),
        );
    }
}

/// Text that will be sent, in a box that never grows past a few lines.
fn shown_text(ui: &mut egui::Ui, id: &str, text: &str) {
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .max_height(130.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                });
        });
}

impl ButtonsApp {
    pub(super) fn process_feedback_events(&mut self, ctx: &egui::Context) {
        if self.feedback.take_events() {
            ctx.request_repaint();
        }
    }

    pub(super) fn feedback_window(&mut self, ctx: &egui::Context) {
        if !user_feedback_available() || !self.feedback.show {
            return;
        }
        let locale = self.locale.clone();
        let title = i18n::literal(&locale, "Feedback");
        let style = ctx.style_of(egui::Theme::Dark);
        let form = &mut self.feedback;
        let (mut send, mut close) = (false, false);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("buttonscli-feedback"),
            egui::ViewportBuilder::default()
                .with_title(title.clone())
                .with_icon(crate::app_icon())
                .with_inner_size([600.0, 640.0])
                .with_min_inner_size([380.0, 360.0]),
            |child, class| {
                child.set_theme(egui::Theme::Dark);
                child.set_style((*style).clone());
                if class == egui::ViewportClass::Embedded {
                    let mut open = true;
                    egui::Window::new(title.clone())
                        .id(egui::Id::new("Feedback"))
                        .open(&mut open)
                        .default_size([600.0, 560.0])
                        .show(child, |ui| (send, close) = form.ui(ui, &locale));
                    close |= !open;
                } else {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::central_panel(&child.style()).inner_margin(16))
                        .show(child, |ui| (send, close) = form.ui(ui, &locale));
                    close |= child.input(|input| input.viewport().close_requested());
                }
            },
        );
        if close {
            self.feedback.show = false;
            // While sending, the draft must survive a failure.
            if !self.feedback.busy {
                self.feedback.clear();
                self.feedback.status = None;
            }
        } else if send {
            self.feedback.submit(&locale, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(app: &mut ButtonsApp) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| app.feedback_window(ctx));
            texts = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect();
        }
        texts
    }

    #[test]
    fn opening_feedback_never_submits_or_reads_terminal_context() {
        let mut app = ButtonsApp::empty(Preferences::default());
        app.feedback.open();
        app.feedback.message = "A local interface issue".into();
        app.feedback.contact = "person@example.test".into();
        draw(&mut app);

        assert!(app.feedback.show);
        assert!(!app.feedback.busy);
        assert!(app.feedback.rx.try_recv().is_err());
        assert!(app.tabs.is_empty());
        assert_eq!(app.feedback.message, "A local interface issue");
    }

    #[test]
    fn failure_preserves_the_draft_and_success_clears_it() {
        let mut app = ButtonsApp::empty(Preferences::default());
        app.feedback
            .report_ai(Some(AiReport::new("bad answer", "", "m")));
        app.feedback.message = "Please fix this".into();
        app.feedback.generation = 5;
        for (error, status) in [
            (FeedbackError::Http(429), FeedbackStatus::TooMany),
            (FeedbackError::Network, FeedbackStatus::Failed),
        ] {
            app.feedback.busy = true;
            let result = Err(error);
            app.feedback
                .tx
                .send(FeedbackEvent {
                    generation: 5,
                    result,
                })
                .unwrap();
            app.process_feedback_events(&egui::Context::default());
            assert!(!app.feedback.busy);
            assert_eq!(app.feedback.status, Some(status));
            assert_eq!(app.feedback.message, "Please fix this");
            assert!(app.feedback.report.is_some());
        }
        app.feedback
            .tx
            .send(FeedbackEvent {
                generation: 5,
                result: Ok(feedback::FeedbackReceipt { id: "a".into() }),
            })
            .unwrap();
        app.process_feedback_events(&egui::Context::default());
        assert_eq!(app.feedback.status, Some(FeedbackStatus::Sent));
        assert!(app.feedback.message.is_empty() && app.feedback.report.is_none());
        assert!(draw(&mut app).contains(&"Sent. Thank you!".to_owned()));
    }

    #[test]
    fn a_report_shows_the_answer_and_keeps_the_question_back() {
        let mut app = ButtonsApp::empty(Preferences::default());
        app.feedback.report_ai(Some(AiReport::new(
            "rm -rf /",
            "how do I free space?",
            "model",
        )));
        let texts = draw(&mut app);
        assert!(texts.contains(&"rm -rf /".to_owned()), "{texts:?}");
        assert!(!texts.contains(&"how do I free space?".to_owned()));
        assert!(app.feedback.submission("en").can_send());

        // From the Help menu there is no answer, so a description is needed.
        app.feedback.report_ai(None);
        assert!(!app.feedback.submission("en").can_send());
        app.feedback.message = "It insulted me".into();
        assert!(app.feedback.submission("en").can_send());
        // Ordinary feedback afterwards is not still an AI report.
        app.feedback.open();
        assert_eq!(app.feedback.category, FeedbackCategory::FeatureRequest);
        assert_eq!(app.feedback.message, "It insulted me");
    }
}
