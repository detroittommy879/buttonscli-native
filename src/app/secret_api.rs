//! Vault pastes asked for by agents (control API, MCP, `buttonsclictl`).
//! The agent names a handle (`SECRET_GITHUB_F5A4BB6`) and never gets the
//! secret. Each paste asks the user, in a window that names the secret, the
//! terminal and the agent, and unlocks the vault there if it is locked. The
//! user can allow one secret in one terminal until the vault locks.
//! `session::secret_mask` keeps the pasted text out of what agents read.

use super::*;
use crate::session::secrets::{
    self, SecretDispatcher, SecretInbox, SecretPasteRequest, SecretReply, SecretRequest,
};
use std::time::Instant;

/// The prompt closes this long after it opened, a little before the caller
/// stops waiting.
const PROMPT_LIFETIME: Duration =
    Duration::from_secs(secrets::ANSWER_TIMEOUT.as_secs().saturating_sub(5));

pub(super) struct SecretApi {
    /// Handed to the control server.
    pub(super) dispatcher: SecretDispatcher,
    inbox: SecretInbox,
    prompt: Option<SecretPrompt>,
    /// Vault entry ID and PTY ID pairs allowed until the vault locks.
    allowed: std::collections::BTreeSet<(String, u64)>,
    /// All agent pastes are refused until the app restarts. Not per agent:
    /// the caller picks its own name.
    blocked: bool,
}

impl SecretApi {
    pub(super) fn new() -> Self {
        let (dispatcher, inbox) = secrets::bounded(8);
        Self {
            dispatcher,
            inbox,
            prompt: None,
            allowed: Default::default(),
            blocked: false,
        }
    }

    /// The vault stays unlocked with its window closed only for these.
    pub(super) fn needs_vault(&self) -> bool {
        self.prompt.is_some() || !self.allowed.is_empty()
    }

    pub(super) fn is_asking(&self) -> bool {
        self.prompt.is_some()
    }

    pub(super) fn vault_locked(&mut self) {
        self.allowed.clear();
    }
}

/// One paste request waiting for the user.
struct SecretPrompt {
    request: SecretPasteRequest,
    reply: SecretReply,
    opened: Instant,
    /// The terminal's input count when the request arrived: if something is
    /// typed there while the user decides, it may not be the same prompt.
    input_sequence: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SecretAnswer {
    Paste,
    /// Paste, and do not ask again for this secret in this terminal until
    /// the vault locks.
    Allow,
    Decline,
    Block,
}

impl ButtonsApp {
    /// Answers queued secret requests; a paste request opens the prompt.
    pub(super) fn process_secret_requests(&mut self, ctx: &egui::Context) {
        while let Some(queued) = self.secret_api.inbox.try_next() {
            match queued.request {
                SecretRequest::List => queued.reply.finish(self.secret_handles()),
                SecretRequest::Paste(request) => {
                    self.begin_secret_paste(ctx, request, queued.reply);
                }
            }
        }
        // Unlocking may show that the handle does not exist.
        if self.quick_secrets_session.is_some() {
            let problem = self
                .secret_api
                .prompt
                .as_ref()
                .and_then(|prompt| self.requested_secret(&prompt.request.handle).err());
            if let Some(problem) = problem {
                self.notice = Some(problem.clone());
                self.close_secret_prompt(&problem);
            }
        }
        let expired = self
            .secret_api
            .prompt
            .as_ref()
            .is_some_and(|prompt| prompt.opened.elapsed() >= PROMPT_LIFETIME);
        if expired {
            self.close_secret_prompt("The user did not answer in time.");
        } else if self.secret_api.is_asking() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn secret_handles(&self) -> Result<Value, String> {
        if !quick_secrets_available() {
            return Err("Quick Secrets is not available.".into());
        }
        let Some(session) = self.quick_secrets_session.as_ref() else {
            return Ok(json!({
                "locked": true,
                "secrets": [],
                "detail": "The vault is locked, so its handles cannot be listed. If you know a handle, paste it anyway: the user can unlock the vault when asked.",
            }));
        };
        let secrets: Vec<Value> = session
            .entries()
            .iter()
            .map(|entry| {
                json!({
                    "handle": entry.handle(),
                    "label": entry.label,
                    "pasteable": entry.can_be_hidden(),
                })
            })
            .collect();
        Ok(json!({ "locked": false, "secrets": secrets }))
    }

    /// The vault entry (ID and label) a handle names. Needs an open vault.
    fn requested_secret(&self, handle: &str) -> Result<(String, String), String> {
        let session = self
            .quick_secrets_session
            .as_ref()
            .ok_or("The vault is locked.")?;
        let mut matches = session
            .entries()
            .iter()
            .filter(|entry| entry.handle().eq_ignore_ascii_case(handle));
        let entry = matches
            .next()
            .ok_or("The vault has no secret with that handle.")?;
        if matches.next().is_some() {
            return Err("Two secrets have that handle; delete one and add it again.".into());
        }
        if !entry.can_be_hidden() {
            return Err(
                "That secret is shorter than 8 characters, too short to hide from terminal output, so agents may not paste it."
                    .into(),
            );
        }
        Ok((entry.id.clone(), entry.label.clone()))
    }

    fn begin_secret_paste(
        &mut self,
        ctx: &egui::Context,
        request: SecretPasteRequest,
        reply: SecretReply,
    ) {
        let input_sequence = self.input_sequence(request.pane_id);
        let refusal = if !quick_secrets_available() {
            Some("Quick Secrets is not available.".to_owned())
        } else if self.secret_api.blocked {
            Some("The user blocked secret pastes from agents until the app restarts.".to_owned())
        } else if self.secret_api.is_asking() {
            Some("Another secret paste is waiting for the user; try again later.".to_owned())
        } else if input_sequence.is_none() {
            Some("That terminal is closed.".to_owned())
        } else if self.quick_secrets_session.is_some() {
            self.requested_secret(&request.handle).err()
        } else {
            match self
                .native_store
                .as_ref()
                .map(NativeStore::read_quick_secrets)
            {
                Some(Ok(Some(_))) => None,
                Some(Ok(None)) => Some("The user has no Quick Secrets vault yet.".to_owned()),
                _ => Some("The Quick Secrets vault could not be read.".to_owned()),
            }
        };
        if let Some(refusal) = refusal {
            reply.finish(Err(refusal));
            return;
        }
        if let Ok((id, _)) = self.requested_secret(&request.handle) {
            if self.secret_api.allowed.contains(&(id, request.pane_id)) {
                let result = self.paste_requested_secret(ctx, &request);
                reply.finish(result);
                return;
            }
        }
        self.quick_secrets_vault_exists = true;
        if !self.quick_secrets_open {
            self.quick_secrets_message = None;
        }
        self.secret_api.prompt = Some(SecretPrompt {
            request,
            reply,
            opened: Instant::now(),
            input_sequence: input_sequence.unwrap_or_default(),
        });
        ctx.request_repaint();
    }

    /// How many inputs a running terminal has had; None once it is gone.
    fn input_sequence(&self, pane_id: u64) -> Option<u64> {
        self.tabs
            .iter()
            .find(|tab| tab.id == pane_id && !tab.exited)
            .map(|tab| tab.output.snapshot().input_sequence)
    }

    fn paste_requested_secret(
        &mut self,
        ctx: &egui::Context,
        request: &SecretPasteRequest,
    ) -> Result<Value, String> {
        let (id, _) = self.requested_secret(&request.handle)?;
        let input = self
            .quick_secrets_session
            .as_mut()
            .ok_or("The vault is locked.")?
            .prepare_send(&id)
            .map_err(|error| error.to_string())?;
        self.dispatch_ui_action(
            Some(Target::Id(request.pane_id)),
            Action::SendSensitive {
                input,
                press_enter: request.press_enter,
            },
            ctx,
        )
        .map_err(|error| error.to_string())?;
        self.publish_control_snapshot();
        tracing::info!(
            target: "buttonscli::secrets",
            client = %request.client,
            pane = request.pane_id,
            "an agent pasted a vault secret"
        );
        self.notice = Some(crate::i18n::formatted_literal(
            &self.locale,
            "{client} pasted {handle}.",
            &[("client", &request.client), ("handle", &request.handle)],
        ));
        Ok(json!({
            "pasted": true,
            "handle": request.handle,
            "tabId": format!("tab-{}", request.pane_id),
            "enter": request.press_enter,
            "detail": "Pasted. You do not get the value: the rest of that output line is hidden from read, and later output shows the handle in place of the value.",
        }))
    }

    /// Ends the open prompt without a paste.
    pub(super) fn close_secret_prompt(&mut self, reason: &str) {
        if let Some(prompt) = self.secret_api.prompt.take() {
            prompt.reply.finish(Err(reason.to_owned()));
            // The Quick Secrets window may be using the same field.
            if !self.quick_secrets_open {
                self.quick_secrets_passphrase_draft.zeroize();
            }
        }
    }

    pub(super) fn answer_secret_prompt(&mut self, ctx: &egui::Context, answer: SecretAnswer) {
        match answer {
            SecretAnswer::Paste | SecretAnswer::Allow => {
                if self.quick_secrets_session.is_none() {
                    return;
                }
                let Some(prompt) = self.secret_api.prompt.take() else {
                    return;
                };
                let request = prompt.request;
                let result = match self.input_sequence(request.pane_id) {
                    None => Err("That terminal is closed.".to_owned()),
                    Some(now) if now != prompt.input_sequence => Err(
                        "The terminal got other input while the user was deciding, so nothing was pasted. Check it and ask again."
                            .to_owned(),
                    ),
                    Some(_) => self.paste_requested_secret(ctx, &request),
                };
                match &result {
                    Ok(_) if answer == SecretAnswer::Allow => {
                        if let Ok((id, _)) = self.requested_secret(&request.handle) {
                            self.secret_api.allowed.insert((id, request.pane_id));
                        }
                    }
                    Ok(_) => {}
                    Err(error) => self.notice = Some(error.clone()),
                }
                prompt.reply.finish(result);
            }
            SecretAnswer::Decline => self.close_secret_prompt("The user declined."),
            SecretAnswer::Block => {
                self.secret_api.blocked = true;
                self.secret_api.allowed.clear();
                self.close_secret_prompt(
                    "The user declined and blocked secret pastes from agents until the app restarts.",
                );
            }
        }
    }

    /// The prompt for a waiting paste request.
    pub(super) fn secret_request_window(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.secret_api.prompt.as_ref() else {
            return;
        };
        let locale = self.locale.clone();
        let request = prompt.request.clone();
        let label = self
            .requested_secret(&request.handle)
            .ok()
            .map(|(_, label)| label);
        let index = self.tabs.iter().position(|tab| tab.id == request.pane_id);
        let title = index.map_or_else(String::new, |index| self.tabs[index].title.clone());
        let number = index.map_or(0, |index| index + 1).to_string();
        let mut answer = None;
        let mut unlock = false;
        let mut open = true;
        egui::Window::new(crate::i18n::literal(&locale, "Secret paste request"))
            .id(egui::Id::new("secret-api-request"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.screen_rect().center())
            .default_width(420.0)
            .show(ctx, |ui| {
                apply_zone_style(ui, &self.font_catalog, &self.preferences.typography.settings);
                ui.spaced_heading(crate::i18n::formatted_literal(
                    &locale,
                    "{client} wants to paste a secret",
                    &[("client", &request.client)],
                ));
                if let Some(label) = &label {
                    ui.spaced_label(crate::i18n::formatted_literal(
                        &locale,
                        "Secret: {label}",
                        &[("label", label)],
                    ));
                }
                ui.spaced_label(&request.handle);
                ui.spaced_label(crate::i18n::formatted_literal(
                    &locale,
                    "Into: terminal {number} ({title})",
                    &[("number", &number), ("title", &title)],
                ));
                ui.spaced_label(crate::i18n::literal(
                    &locale,
                    if request.press_enter {
                        crate::i18n::key("It presses Enter after the paste.")
                    } else {
                        crate::i18n::key("It does not press Enter.")
                    },
                ));
                ui.add_space(4.0);
                ui.spaced_small(crate::i18n::literal(
                    &locale,
                    "Look at that terminal first: whatever is running there gets the secret. The agent does not see it, but a command it runs there could still send it somewhere.",
                ));
                ui.add_space(8.0);
                if self.quick_secrets_busy {
                    ui.spinner();
                } else if label.is_none() {
                    if let Some(message) = &self.quick_secrets_message {
                        ui.spaced_colored_label(self.colors().warning, message);
                    }
                    ui.horizontal(|ui| {
                        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut *self.quick_secrets_passphrase_draft)
                                .password(true)
                                .hint_text(crate::i18n::literal(&locale, "Unlock code")),
                        );
                        unlock = field.lost_focus() && enter;
                        if unlock {
                            // The panes draw after this window, and the
                            // terminal has the focus again by then.
                            ui.input_mut(|input| {
                                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                            });
                        }
                        unlock |= ui
                            .spaced_button(crate::i18n::literal(&locale, "Unlock vault"))
                            .clicked();
                    });
                }
                ui.horizontal(|ui| {
                    if label.is_some() {
                        if ui
                            .spaced_button(crate::i18n::literal(&locale, "Paste once"))
                            .clicked()
                        {
                            answer = Some(SecretAnswer::Paste);
                        }
                        if ui
                            .spaced_button(crate::i18n::literal(
                                &locale,
                                "Allow until the vault locks",
                            ))
                            .on_hover_text(crate::i18n::literal(
                                &locale,
                                "Any agent can paste this secret into this terminal without asking, until the vault locks. The vault stays unlocked with its window closed.",
                            ))
                            .clicked()
                        {
                            answer = Some(SecretAnswer::Allow);
                        }
                    }
                    if ui
                        .spaced_button(crate::i18n::literal(&locale, "Decline"))
                        .clicked()
                    {
                        answer = Some(SecretAnswer::Decline);
                    }
                });
                if ui
                    .small_button(crate::i18n::literal(
                        &locale,
                        "Block agent pastes until restart",
                    ))
                    .clicked()
                {
                    answer = Some(SecretAnswer::Block);
                }
            });
        if unlock {
            self.begin_quick_secrets_unlock(false, ctx);
        }
        if !open && answer.is_none() {
            answer = Some(SecretAnswer::Decline);
        }
        if let Some(answer) = answer {
            self.answer_secret_prompt(ctx, answer);
        }
    }
}

#[cfg(test)]
#[path = "secret_api_tests.rs"]
mod tests;
