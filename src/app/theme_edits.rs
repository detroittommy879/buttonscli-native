//! Saving themes. Two kinds of personal files:
//!
//! - **Themes** the user named. Only a Save button writes them.
//! - **Kept edits** (`metadata.editOf`, `ThemeDefinition::is_edit`): what the
//!   editor keeps by itself when the user switches panes, applies something
//!   else, closes Settings or quits. Each pane (and the shared look) reuses
//!   its own file, and no theme list shows them, so trying things out no
//!   longer fills the Library with numbered copies.
//!
//! "Save changes" writes the edits into the theme they were made to;
//! "Save as new theme" makes a new one. See docs/dev/LOOK-STATE.md.
use super::*;

/// Kept edits no pane, bundle or tab group uses are removed at startup when
/// they are older than this (a copy stays in the debug backups).
pub(super) const KEEP_UNUSED_EDITS: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Where a Save button puts the look being edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ThemeSave {
    /// Into the theme the edits were made to.
    Update,
    /// A new theme with this name (numbered when taken).
    New(String),
}

/// How the open draft is written (`write_theme_draft`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DraftWrite {
    /// The user pressed Save.
    Theme,
    /// Nobody pressed Save: keep the edits aside.
    KeptEdit,
}

/// Where a draft goes on disk.
pub(super) struct DraftFile {
    pub(super) name: String,
    pub(super) file_name: String,
    /// Overwrite `file_name`, if it still has this digest (when known).
    pub(super) replace: bool,
    pub(super) expected: Option<[u8; 32]>,
}

impl ButtonsApp {
    fn personal_theme_id(&self, file_name: &str) -> Option<String> {
        let store = self.native_store.as_ref()?;
        Some(format!(
            "personal:{}:{}",
            store.profile_name(),
            file_name.trim_end_matches(".json")
        ))
    }

    /// The theme "Save changes" writes to for the current edit target, as
    /// (ID, name): the personal theme in use, or the one the kept edits
    /// were made to. `None` for built-in themes: those only save as new.
    pub(super) fn save_target_theme(&self) -> Option<(String, String)> {
        if self.new_draft().is_some() {
            return None;
        }
        let (id, _) = self.edit_target_theme();
        let theme = self.known_theme(&id).then(|| self.themes.get(&id))?;
        let id = theme.edit_of.clone().unwrap_or(id);
        self.themes.personal_document(&id)?;
        Some((id.clone(), self.themes.get(&id).name.clone()))
    }

    /// The theme's name as shown while it is edited ("Snow", also for the
    /// kept edits of Snow).
    pub(super) fn edited_theme_name(&self) -> String {
        if let Some(document) = self.new_draft() {
            let name = crate::theme_files::theme_name_without_edit(document);
            return name.strip_suffix(" Copy").unwrap_or(&name).to_owned();
        }
        let (id, _) = self.edit_target_theme();
        match self.themes.personal_document(&id) {
            Some(document) => crate::theme_files::theme_name_without_edit(document),
            None => self.themes.get(&id).name.clone(),
        }
    }

    /// The open draft when it has no file yet: edits of a built-in theme, or
    /// a look made by AI.
    fn new_draft(&self) -> Option<&Value> {
        (!self.theme_editor.file_exists())
            .then(|| self.theme_editor.draft())
            .flatten()
    }

    /// The edit target shows something no theme holds yet: an edited draft,
    /// kept edits, or (shared look) changed fonts, bars or window settings.
    pub(super) fn theme_has_changes(&self) -> bool {
        self.theme_editing() || (self.edited_pane().is_none() && self.appearance_is_dirty())
    }

    /// The pane the editor works on, if it is still open.
    pub(super) fn edited_pane(&self) -> Option<u64> {
        self.theme_editor
            .pane
            .filter(|pane| self.tabs.iter().any(|tab| tab.id == *pane))
    }

    /// A free name for "Save as new theme".
    pub(super) fn suggested_theme_name(&self) -> String {
        self.unused_theme_name(&self.edited_theme_name())
    }

    /// The Save buttons: the pane's look when one pane is edited, else the
    /// shared look with its fonts, bar colors and window settings.
    pub(super) fn save_theme(&mut self, save: &ThemeSave) {
        self.appearance_save_status = Some(if self.edited_pane().is_some() {
            match self.save_pane_theme(save) {
                Ok(name) => format!("Saved {name}"),
                Err(error) => format!("Save failed: {error}"),
            }
        } else {
            match self.save_shared_theme(save) {
                Ok(name) => format!("Saved {name}"),
                Err(error) => format!("Save failed: {error}"),
            }
        });
        self.theme_editor
            .status
            .clone_from(&self.appearance_save_status);
    }

    fn save_pane_theme(&mut self, save: &ThemeSave) -> Result<String, String> {
        self.sync_theme_editor_to_current();
        if let ThemeSave::New(name) = save {
            self.make_draft_new_theme(name);
        }
        self.theme_editor.status = None;
        if !self.write_theme_draft(DraftWrite::Theme) {
            return Err(self.theme_editor.status.clone().unwrap_or_default());
        }
        Ok(self.edited_theme_name())
    }

    /// Points the draft at a new theme file called `name`, so saving it
    /// leaves the theme it came from alone.
    fn make_draft_new_theme(&mut self, name: &str) {
        let name = self.unused_theme_name(name.trim());
        let Some(mut document) = self.theme_editor.draft().cloned() else {
            return;
        };
        crate::theme_files::clear_edit_mark(&mut document);
        document["metadata"]["createdAt"] = Value::Null;
        self.name_theme_draft(&mut document, &name);
        self.theme_editor.set_draft(document);
    }

    fn save_shared_theme(&mut self, save: &ThemeSave) -> Result<String, String> {
        let store = self
            .native_store
            .clone()
            .ok_or("Native profile storage is unavailable.")?;
        let mut document = self.appearance_copy_document();
        crate::theme_files::clear_edit_mark(&mut document);
        document["metadata"]["updatedAt"] = Value::Null;
        let (id, name) = match save {
            ThemeSave::Update => {
                let (id, name) = self
                    .save_target_theme()
                    .ok_or("built-in themes can't be changed; save as a new theme")?;
                document["metadata"]["name"] = json!(name);
                let file_name = theme_file_name(&id);
                crate::theme_files::set_file_identity(&mut document, &file_name);
                let expected = self.unchanged_theme_digest(&store, &id)?;
                // Checked before anything is written.
                let bytes = crate::theme_files::encoded_theme(&mut document)?;
                self.keep_bundle_looks(&store, &id)?;
                crate::theme_files::replace_theme_file(&store, &file_name, &bytes, Some(expected))?;
                (id, name)
            }
            ThemeSave::New(name) => {
                let name = self.unused_theme_name(name.trim());
                document["metadata"]["name"] = json!(name);
                document["metadata"]["createdAt"] = Value::Null;
                let directory = store.profile_dir().join("themes");
                let file_name = crate::theme_files::unique_file_name(&directory, &name);
                let file = crate::theme_files::save_theme_document(
                    &store,
                    &file_name,
                    &name,
                    &mut document,
                )?;
                let id = self.personal_theme_id(&file).unwrap_or_default();
                (id, name)
            }
        };
        self.clear_theme_preview();
        self.reload_personal_themes();
        // The file holds every shared section, whatever Apply to says.
        // Panes with a theme of their own keep it.
        let theme = self.themes.get(&id).clone();
        let calm = self.preferences.calm_mode;
        self.apply_theme_sources_with(theme, &Default::default(), calm, true);
        // The draft's edits are in the file just saved: the editor must not
        // keep them a second time.
        self.theme_editor.mark_unedited();
        self.load_personal_theme_draft(&id);
        self.appearance_baseline = Some(self.appearance_fingerprint());
        self.persist_native_preferences();
        Ok(name)
    }

    /// The left panel and status bar colors picked by right-click are part of
    /// the shared look on screen, so the shared draft carries them, in the
    /// draft and its original (adopting them is not an edit). Without this,
    /// any theme edit put the bars back to the theme's own colors, and
    /// saving lost them. `picked`: the user picked (or reset) one just now,
    /// so it wins over the draft and shows in an open preview.
    pub(super) fn adopt_bar_colors_into_draft(&mut self, picked: bool) {
        if self.theme_editor.pane.is_some() || !self.preferences.theme_apply.app {
            return;
        }
        let theme = &self.themes.get(&self.preferences.app_theme_id).colors;
        let bars = [
            (
                "/theme/app/presetDock/background",
                &self.preferences.dock_background_override,
                theme.dock_background,
            ),
            (
                "/theme/app/statusBar/background",
                &self.preferences.status_background_override,
                theme.status_background,
            ),
        ];
        let Some(session) = &mut self.theme_editor.session else {
            return;
        };
        for (pointer, color, own) in bars {
            let edited = session.document.pointer(pointer) != session.original.pointer(pointer);
            let color = match color {
                Some(color) if picked || !edited => json!(color),
                None if picked && !edited => json!(crate::theme::to_hex(own)),
                _ => continue,
            };
            for document in [&mut session.document, &mut session.original] {
                if document.pointer(pointer) != Some(&color) {
                    set_theme_document_value(document, pointer, color.clone());
                }
            }
        }
        if picked && self.previewing_theme_draft() {
            self.preview_personal_theme_draft();
        }
    }

    /// Takes the edits away: the target shows the theme they were made to.
    pub(super) fn undo_theme_edits(&mut self) {
        let (id, _) = self.edit_target_theme();
        let origin = self
            .known_theme(&id)
            .then(|| self.themes.get(&id).edit_of.clone())
            .flatten()
            .filter(|origin| self.known_theme(origin));
        self.cancel_personal_theme_draft();
        if let Some(theme_id) = origin {
            let pane = self.edited_pane();
            self.change_look(
                apply_look::LookChange::UndoEdit { theme_id, pane },
                apply_look::LookSource::User("Undo theme changes"),
            );
            self.theme_editor.session = None;
            self.sync_theme_editor_to_current();
            self.theme_editor.status = Some(crate::i18n::literal(
                &self.locale,
                "Unsaved theme edits were canceled.",
            ));
        }
    }

    /// Where theme `id` is on screen or saved, for the Save button's hover.
    fn theme_users(&self, id: &str) -> Vec<String> {
        let shown = |theme: &str| {
            theme == id
                || (self.known_theme(theme)
                    && self.themes.get(theme).edit_of.as_deref() == Some(id))
        };
        let mut users = Vec::new();
        let prefs = &self.preferences;
        if [
            &prefs.theme_id,
            &prefs.app_theme_id,
            &prefs.terminal_theme_id,
        ]
        .into_iter()
        .any(|theme| shown(theme))
        {
            users.push(crate::i18n::literal(&self.locale, "the shared look"));
        }
        for tab in &self.tabs {
            // Panes with kept edits of their own keep those.
            if self.theme_overrides.get(&tab.id).map(String::as_str) == Some(id) {
                users.push(tab.title.clone());
            }
        }
        users
    }

    /// "Pane 2" or "Shared look": what the Save buttons save.
    fn save_scope_label(&self) -> String {
        match (self.edited_pane(), self.edit_target_theme().1) {
            (Some(_), Some(number)) => crate::i18n::formatted_literal(
                &self.locale,
                "Pane {number}",
                &[("number", &number.to_string())],
            ),
            (Some(_), None) => crate::i18n::literal(&self.locale, "This pane"),
            (None, _) => crate::i18n::literal(&self.locale, "Shared look"),
        }
    }

    /// The button that writes the edits into their theme, when it is one of
    /// the user's own.
    fn save_changes_button(&self, ui: &mut egui::Ui) -> Option<ThemeSave> {
        let (id, name) = self.save_target_theme()?;
        let mut hover = crate::i18n::literal(
            &self.locale,
            "Update this theme everywhere it is used. Theme bundles keep the look they were saved with.",
        );
        let users = self.theme_users(&id);
        if !users.is_empty() {
            hover.push('\n');
            hover.push_str(&crate::i18n::formatted_literal(
                &self.locale,
                "Used by: {users}",
                &[("users", &users.join(", "))],
            ));
        }
        ui.add_enabled(
            self.theme_has_changes(),
            crate::ui_text::button(
                ui,
                crate::i18n::formatted_literal(
                    &self.locale,
                    "Save changes to {name}",
                    &[("name", &name)],
                ),
            ),
        )
        .on_hover_text(hover)
        .clicked()
        .then_some(ThemeSave::Update)
    }

    /// Name field and button of "Save as new theme".
    fn new_theme_fields(&mut self, ui: &mut egui::Ui) -> Option<ThemeSave> {
        let key = self.edited_theme_name();
        if self.new_theme_name.as_ref().map(|(theme, _)| theme) != Some(&key) {
            self.new_theme_name = Some((key, self.suggested_theme_name()));
        }
        let (_, name) = self.new_theme_name.as_mut()?;
        let field = ui.add(
            egui::TextEdit::singleline(name)
                .hint_text(crate::i18n::literal(&self.locale, "theme name"))
                .desired_width(200.0)
                .char_limit(80),
        );
        let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let ready = !name.trim().is_empty();
        let clicked = ui
            .add_enabled(
                ready,
                crate::ui_text::button(ui, crate::i18n::literal(&self.locale, "Save as new theme")),
            )
            .clicked();
        (ready && (clicked || enter)).then(|| ThemeSave::New(name.clone()))
    }

    /// A menu with both ways to save (Library, Settings footer).
    pub(super) fn save_theme_menu(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(self.save_scope_label()).strong());
        let update = self.save_changes_button(ui);
        let new = self.new_theme_fields(ui);
        if let Some(save) = update.or(new) {
            self.save_theme(&save);
            self.new_theme_name = None;
            ui.close_menu();
        }
    }

    /// The editor's one save row, the same on the Edit and Shaders pages:
    /// what is being edited, Save changes, Save as new theme, Undo changes.
    pub(super) fn theme_save_row(&mut self, ui: &mut egui::Ui) {
        let changed = self.theme_has_changes();
        let colors = self.colors();
        ui.spaced_label(
            RichText::new(crate::i18n::formatted_literal(
                &self.locale,
                if changed {
                    crate::i18n::key("{where}: {name}, with unsaved changes")
                } else {
                    crate::i18n::key("{where}: {name}, no changes")
                },
                &[
                    ("where", &self.save_scope_label()),
                    ("name", &self.edited_theme_name()),
                ],
            ))
            .color(if changed { colors.accent } else { colors.muted }),
        );
        let mut save = None;
        let mut undo = false;
        wrapping_row(ui, |ui| {
            save = self.save_changes_button(ui);
            save = save.take().or(self.new_theme_fields(ui));
            undo = ui
                .add_enabled_ui(self.theme_editing(), |ui| {
                    crate::ui_text::safe_button(
                        ui,
                        crate::i18n::literal(&self.locale, "Undo changes"),
                    )
                })
                .inner
                .on_hover_text(crate::i18n::literal(
                    &self.locale,
                    "Go back to the theme as it was last saved.",
                ))
                .clicked();
        });
        if let Some(save) = save {
            self.save_theme(&save);
            self.new_theme_name = None;
        } else if undo {
            self.undo_theme_edits();
        }
        if let Some(status) = &self.theme_editor.status {
            ui.spaced_label(status);
        }
    }

    /// There are theme edits to undo (not only fonts or window settings,
    /// which Revert & close handles).
    fn theme_editing(&self) -> bool {
        let (id, _) = self.edit_target_theme();
        self.theme_draft_edited() || (self.known_theme(&id) && self.themes.get(&id).is_edit())
    }

    /// Something besides the edit target uses this theme, so kept edits must
    /// go to another file.
    fn used_besides_target(&self, id: &str) -> bool {
        let pane = self.edited_pane();
        let prefs = &self.preferences;
        let scopes = &prefs.theme_apply;
        let shared = pane.is_none();
        let own = |ticked: bool| shared && ticked;
        self.theme_overrides
            .iter()
            .any(|(tab, theme)| Some(*tab) != pane && theme == id)
            || (!own(scopes.app) && prefs.app_theme_id == id)
            || (!own(scopes.terminal) && prefs.terminal_theme_id == id)
            || (!own(scopes.gradient) && prefs.gradient_theme_id == id)
            || (!own(scopes.effects) && prefs.effects_theme_id == id)
            || (!shared && prefs.theme_id == id)
            || prefs.favorite_theme_ids.iter().any(|theme| theme == id)
            || prefs
                .theme_bundles
                .iter()
                .any(|bundle| bundle_theme_ids(bundle).any(|theme| theme == id))
            || prefs.tab_groups.groups.iter().any(|group| {
                group
                    .tabs
                    .iter()
                    .any(|tab| tab.theme_id.as_deref() == Some(id))
            })
            || self
                .recently_closed
                .iter()
                .any(|tab| tab.theme_override.as_deref() == Some(id))
    }

    /// Decides the file the open draft goes to, and marks or unmarks
    /// `document` as kept edits to match.
    pub(super) fn draft_file(
        &self,
        store: &NativeStore,
        document: &mut Value,
        write: DraftWrite,
    ) -> Result<DraftFile, String> {
        let directory = store.profile_dir().join("themes");
        let file_name = self.theme_editor.file_name().map(str::to_owned);
        let exists = self.theme_editor.file_exists();
        let own_id = file_name
            .as_deref()
            .and_then(|file| self.personal_theme_id(file));
        let origin = crate::theme_files::edit_of(document).map(str::to_owned);
        let name = crate::theme_files::theme_name_without_edit(document);
        let new_file = |name: String| DraftFile {
            file_name: crate::theme_files::unique_file_name(&directory, &name),
            name,
            replace: false,
            expected: None,
        };
        match write {
            DraftWrite::KeptEdit => {
                let reusable = exists
                    && origin.is_some()
                    && own_id
                        .as_deref()
                        .is_some_and(|id| !self.used_besides_target(id));
                if let (true, Some(file_name)) = (reusable, file_name) {
                    return Ok(DraftFile {
                        name,
                        file_name,
                        replace: true,
                        expected: self.theme_editor.file_digest(),
                    });
                }
                let origin = origin
                    .or_else(|| own_id.filter(|_| exists))
                    .or_else(|| {
                        // The editor calls its draft of a built-in theme
                        // "<theme> Copy". Any other new draft is a look of
                        // its own, not edits of a theme.
                        let source = name.strip_suffix(" Copy")?;
                        document["metadata"]["name"] = json!(source);
                        self.theme_editor.source_id().map(str::to_owned)
                    })
                    .unwrap_or_default();
                crate::theme_files::mark_edit(document, &origin);
                Ok(new_file(
                    document["metadata"]["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                ))
            }
            DraftWrite::Theme => {
                let Some(origin) = origin else {
                    return Ok(DraftFile {
                        file_name: file_name.unwrap_or_else(|| {
                            crate::theme_files::unique_file_name(&directory, &name)
                        }),
                        name,
                        replace: exists,
                        expected: exists.then(|| self.theme_editor.file_digest()).flatten(),
                    });
                };
                crate::theme_files::clear_edit_mark(document);
                if self.themes.personal_document(&origin).is_some() {
                    return Ok(DraftFile {
                        name,
                        file_name: theme_file_name(&origin),
                        replace: true,
                        expected: Some(self.unchanged_theme_digest(store, &origin)?),
                    });
                }
                let name = self.unused_theme_name(&name);
                document["metadata"]["name"] = json!(name);
                Ok(new_file(name))
            }
        }
    }

    /// The digest of a theme's file, if the file is still what was loaded.
    /// Otherwise saving over it would drop what another window or editor
    /// wrote.
    pub(super) fn unchanged_theme_digest(
        &self,
        store: &NativeStore,
        id: &str,
    ) -> Result<[u8; 32], String> {
        let file_name = theme_file_name(id);
        let digest = store
            .theme_file_digest(&file_name)
            .map_err(|error| error.to_string())?;
        let path = store.profile_dir().join("themes").join(&file_name);
        let on_disk = crate::theme_files::read_theme_file(&path)?;
        if self.themes.personal_document(id) != Some(&on_disk) {
            return Err(crate::storage::store::StoreError::ThemeChanged.to_string());
        }
        Ok(digest)
    }

    /// Before theme `id` is overwritten: a bundle must keep the look it was
    /// saved with, so bundles using it move to a kept copy of the old
    /// version. Nothing is written when no bundle uses it.
    pub(super) fn keep_bundle_looks(
        &mut self,
        store: &NativeStore,
        id: &str,
    ) -> Result<(), String> {
        let used = self
            .preferences
            .theme_bundles
            .iter()
            .any(|bundle| bundle_theme_ids(bundle).any(|theme| theme == id));
        let Some(mut document) = self.themes.personal_document(id).filter(|_| used).cloned() else {
            return Ok(());
        };
        // No origin: saving from this copy must not put the old look back
        // into the theme.
        crate::theme_files::mark_edit(&mut document, "");
        let name = document["metadata"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let directory = store.profile_dir().join("themes");
        let file_name = crate::theme_files::unique_file_name(&directory, &name);
        let file =
            crate::theme_files::save_theme_document(store, &file_name, &name, &mut document)?;
        let copy = self.personal_theme_id(&file).unwrap_or_default();
        for bundle in &mut self.preferences.theme_bundles {
            for theme in bundle_theme_ids_mut(bundle) {
                if theme == id {
                    theme.clone_from(&copy);
                }
            }
        }
        // The bundles now name a file the catalog has not read yet.
        self.reload_personal_themes();
        Ok(())
    }
}

/// `personal:<profile>:<stem>` → `<stem>.json`.
pub(super) fn theme_file_name(id: &str) -> String {
    format!("{}.json", id.rsplit(':').next().unwrap_or(id))
}

/// Every theme a bundle names.
pub(super) fn bundle_theme_ids(
    bundle: &crate::settings::ThemeBundle,
) -> impl Iterator<Item = &String> {
    [
        &bundle.theme_id,
        &bundle.app_theme_id,
        &bundle.terminal_theme_id,
        &bundle.gradient_theme_id,
        &bundle.effects_theme_id,
    ]
    .into_iter()
    .chain(
        bundle
            .panes
            .iter()
            .filter_map(|look| look.theme_id.as_ref()),
    )
}

fn bundle_theme_ids_mut(
    bundle: &mut crate::settings::ThemeBundle,
) -> impl Iterator<Item = &mut String> {
    [
        &mut bundle.theme_id,
        &mut bundle.app_theme_id,
        &mut bundle.terminal_theme_id,
        &mut bundle.gradient_theme_id,
        &mut bundle.effects_theme_id,
    ]
    .into_iter()
    .chain(
        bundle
            .panes
            .iter_mut()
            .filter_map(|look| look.theme_id.as_mut()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(panes: usize, label: &str) -> (egui::Context, ButtonsApp, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "buttonscli-theme-edits-{label}-{}-{:x}",
            std::process::id(),
            fastrand::u64(..)
        ));
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(base.join("native")),
            base.join("legacy"),
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut preferences = Preferences::default();
        preferences.normalize_theme_sources();
        let mut app = ButtonsApp::empty(preferences);
        app.native_store = Some(store);
        for _ in 0..panes {
            app.open_tab_with_profile(ctx.clone(), crate::assistant::virtual_terminal::PROFILE_ID);
        }
        app.ensure_appearance_baseline();
        (ctx, app, base)
    }

    fn edit(app: &mut ButtonsApp, color: &str) {
        app.sync_theme_editor_to_current();
        let mut draft = app.theme_editor.draft().cloned().unwrap();
        set_theme_document_value(&mut draft, "/theme/terminal/background", json!(color));
        app.theme_editor.set_draft(draft);
        app.preview_personal_theme_draft();
    }

    fn background(app: &ButtonsApp, index: usize) -> String {
        app.terminal_presentation_for(app.tabs[index].id)
            .terminal_colors
            .background
    }

    fn files(app: &ButtonsApp) -> usize {
        let dir = app.native_store.as_ref().unwrap().profile_dir();
        std::fs::read_dir(dir.join("themes")).map_or(0, Iterator::count)
    }

    /// The themes the Library lists besides the built-in ones.
    fn listed(app: &ButtonsApp) -> Vec<String> {
        crate::theme_browser::matches(
            app.themes.all(),
            "",
            Default::default(),
            Default::default(),
            &[],
        )
        .into_iter()
        .map(|index| &app.themes.all()[index])
        .filter(|theme| theme.id.starts_with("personal:"))
        .map(|theme| theme.name.clone())
        .collect()
    }

    /// Saves pane `index`'s look as the theme `name` and returns its ID.
    fn save_new(app: &mut ButtonsApp, index: usize, name: &str, color: &str) -> String {
        app.retarget_theme_editor(Some(app.tabs[index].id)).unwrap();
        edit(app, color);
        app.save_theme(&ThemeSave::New(name.into()));
        assert_eq!(listed(app), [name], "{:?}", app.theme_editor.status);
        app.theme_overrides[&app.tabs[index].id].clone()
    }

    #[test]
    fn tweaking_panes_over_and_over_never_adds_themes_to_the_library() {
        let (_ctx, mut app, base) = test_app(2, "no-copies");
        let panes = [app.tabs[0].id, app.tabs[1].id];
        for round in 0..6 {
            for (index, pane) in panes.into_iter().enumerate() {
                app.retarget_theme_editor(Some(pane)).unwrap();
                edit(&mut app, &format!("#10{round}0{index}0"));
            }
        }
        app.retarget_theme_editor(None).unwrap();
        assert_eq!(background(&app, 0), "#105000");
        assert_eq!(background(&app, 1), "#105010");
        assert_eq!(files(&app), 2, "one kept file per pane, reused");
        assert!(listed(&app).is_empty(), "{:?}", listed(&app));
        assert!(app.random_theme_id("").is_some());
        app.preferences.shuffle.pool = crate::settings::ShufflePool::Mine;
        assert!(app.shuffle_pool().is_empty(), "Shuffle skips kept edits");

        // A restart brings both looks back.
        let mut catalog = ThemeCatalog::load();
        let store = app.native_store.as_ref().unwrap();
        assert!(catalog
            .load_personal(store.profile_name(), &store.profile_dir())
            .is_empty());
        let mut restored: Vec<String> = app
            .preferences_to_save()
            .pane_looks
            .iter()
            .map(|look| catalog.get(look.theme_id.as_ref().unwrap()))
            .inspect(|theme| assert!(theme.is_edit()))
            .map(|theme| theme.terminal_colors.background.clone())
            .collect();
        restored.sort();
        assert_eq!(restored, ["#105000", "#105010"]);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_theme_changes_only_on_save_and_then_everywhere_but_in_bundles() {
        let (ctx, mut app, base) = test_app(2, "save-updates");
        let snow = save_new(&mut app, 0, "Snow", "#111111");
        app.set_theme_for_tab(1, &snow);
        app.save_theme_bundle("Winter").unwrap();

        app.retarget_theme_editor(Some(app.tabs[0].id)).unwrap();
        assert!(!app.theme_has_changes());
        edit(&mut app, "#222222");
        assert!(app.theme_has_changes());
        app.retarget_theme_editor(Some(app.tabs[1].id)).unwrap();
        assert_eq!(app.themes.get(&snow).terminal_colors.background, "#111111");
        assert_eq!(background(&app, 0), "#222222");
        assert_eq!(background(&app, 1), "#111111");

        // Back on pane 1 the kept edits still belong to Snow.
        app.retarget_theme_editor(Some(app.tabs[0].id)).unwrap();
        assert!(app.theme_has_changes(), "kept, not saved");
        assert_eq!(app.edited_theme_name(), "Snow");
        assert_eq!(
            app.save_target_theme(),
            Some((snow.clone(), "Snow".to_owned()))
        );
        app.save_theme(&ThemeSave::Update);
        assert!(!app.theme_has_changes(), "{:?}", app.theme_editor.status);
        assert_eq!(app.theme_overrides[&app.tabs[0].id], snow);
        assert_eq!(app.themes.get(&snow).name, "Snow");
        assert!(!app.themes.get(&snow).is_edit());
        assert_eq!(background(&app, 0), "#222222");
        assert_eq!(background(&app, 1), "#222222", "the other pane follows");
        assert_eq!(listed(&app), ["Snow"]);

        // The bundle still brings the look it was saved with.
        app.apply_theme_bundle(&ctx, "Winter").unwrap();
        assert_eq!(background(&app, 0), "#111111");
        assert_eq!(background(&app, 1), "#111111");
        // Saving again makes no further copies: the bundle has its own.
        app.set_theme_for_tab(0, &snow);
        app.retarget_theme_editor(Some(app.tabs[0].id)).unwrap();
        let before = files(&app);
        edit(&mut app, "#333333");
        app.save_theme(&ThemeSave::Update);
        assert_eq!(files(&app), before);
        assert_eq!(app.themes.get(&snow).terminal_colors.background, "#333333");
        // The bundle's old copy never offers to overwrite Snow.
        app.retarget_theme_editor(Some(app.tabs[1].id)).unwrap();
        assert_eq!(app.save_target_theme(), None);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn undo_changes_goes_back_to_the_theme_even_after_the_edits_were_kept() {
        let (_ctx, mut app, base) = test_app(1, "undo");
        let snow = save_new(&mut app, 0, "Snow", "#111111");
        edit(&mut app, "#222222");
        app.autosave_theme_draft().unwrap();
        assert_ne!(app.theme_overrides[&app.tabs[0].id], snow);
        app.undo_theme_edits();
        assert_eq!(app.theme_overrides[&app.tabs[0].id], snow);
        assert_eq!(background(&app, 0), "#111111");
        assert!(!app.theme_has_changes());

        // A pane that showed the shared look goes back to sharing it.
        app.use_shared_look(0);
        let pane = app.tabs[0].id;
        app.retarget_theme_editor(Some(pane)).unwrap();
        edit(&mut app, "#333333");
        app.autosave_theme_draft().unwrap();
        assert!(app.theme_overrides.contains_key(&pane));
        app.undo_theme_edits();
        assert!(!app.theme_overrides.contains_key(&pane));
        assert!(!app.theme_has_changes());

        // The shared look works the same way.
        app.retarget_theme_editor(None).unwrap();
        let shared = app.preferences.theme_id.clone();
        let before = background(&app, 0);
        edit(&mut app, "#444444");
        app.autosave_theme_draft().unwrap();
        assert_eq!(background(&app, 0), "#444444");
        app.undo_theme_edits();
        assert_eq!(app.preferences.theme_id, shared);
        assert_eq!(background(&app, 0), before);
        assert!(!app.theme_has_changes());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn opening_the_shaders_page_is_not_an_edit() {
        let (ctx, mut app, base) = test_app(1, "shaders-page");
        let mut draft = app.theme_editor.draft().cloned();
        if draft.is_none() {
            app.sync_theme_editor_to_current();
            draft = app.theme_editor.draft().cloned();
        }
        let mut draft = draft.unwrap();
        draft["effects"]
            .as_object_mut()
            .unwrap()
            .remove("shaderBackground");
        let session = app.theme_editor.session.as_mut().unwrap();
        session.original = draft.clone();
        session.document = draft;
        fonts::install(&ctx, &app.font_catalog);
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.shader_settings(ui));
            });
        }
        assert!(app.theme_editor.draft().is_some());
        assert!(!app.theme_draft_edited());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn saving_the_shared_look_updates_its_theme_with_fonts_and_bar_colors() {
        let (_ctx, mut app, base) = test_app(1, "shared-update");
        app.preferences.typography.shell.size = 21.0;
        app.save_theme(&ThemeSave::New("Mine".into()));
        let mine = app.preferences.theme_id.clone();
        assert_eq!(listed(&app), ["Mine"], "{:?}", app.appearance_save_status);
        app.preferences.typography.shell.size = 23.0;
        app.preferences.status_background_override = Some("#345678".into());
        edit(&mut app, "#222222");
        assert_eq!(
            crate::theme::to_hex(app.colors().status_background),
            "#345678",
            "editing the theme keeps a picked bar color on screen"
        );
        app.save_theme(&ThemeSave::Update);
        assert_eq!(app.preferences.theme_id, mine);
        assert_eq!(listed(&app), ["Mine"], "{:?}", app.appearance_save_status);
        let theme = app.themes.get(&mine);
        assert_eq!(theme.terminal_colors.background, "#222222");
        assert_eq!(theme.typography.as_ref().unwrap().shell.size, 23.0);
        assert_eq!(
            crate::theme::to_hex(theme.colors.status_background),
            "#345678"
        );
        assert!(!app.theme_has_changes());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn saving_never_overwrites_a_theme_changed_outside_the_app() {
        let (_ctx, mut app, base) = test_app(1, "changed-outside");
        let snow = save_new(&mut app, 0, "Snow", "#111111");
        edit(&mut app, "#222222");
        app.autosave_theme_draft().unwrap();
        let store = app.native_store.clone().unwrap();
        let mut outside = app.themes.personal_document(&snow).cloned().unwrap();
        outside["theme"]["terminal"]["background"] = json!("#999999");
        let bytes = serde_json::to_vec(&outside).unwrap();
        store
            .write_theme_file(&theme_file_name(&snow), &bytes, true)
            .unwrap();
        app.save_theme(&ThemeSave::Update);
        assert!(app
            .appearance_save_status
            .as_deref()
            .unwrap()
            .starts_with("Save failed:"));
        assert_eq!(background(&app, 0), "#222222", "the edits are still there");
        let path = store.profile_dir().join("themes/snow.json");
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn an_ai_look_with_its_own_name_never_offers_to_replace_the_theme_in_use() {
        let (_ctx, mut app, base) = test_app(1, "ai-look");
        save_new(&mut app, 0, "Snow", "#111111");
        let mut look = app.theme_editor.draft().cloned().unwrap();
        app.name_theme_draft(&mut look, "Neon Rain");
        app.theme_editor.set_draft(look);
        assert_eq!(app.save_target_theme(), None);
        assert_eq!(app.suggested_theme_name(), "Neon Rain");
        // Named looks are themes: leaving the pane saves this one as such.
        app.autosave_theme_draft().unwrap();
        assert_eq!(listed(&app), ["Neon Rain", "Snow"]);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn switching_profiles_shows_and_keeps_the_new_profiles_pane_looks() {
        let (ctx, mut app, base) = test_app(2, "profile-looks");
        let store = app.native_store.clone().unwrap();
        std::fs::create_dir_all(base.join("native/profiles/other")).unwrap();
        let other = store.switch_profile("other").unwrap();
        let font = fonts::PaneFont::from(&app.preferences.typography);
        app.pane_fonts.insert(app.tabs[0].id, font);
        app.set_theme_for_tab(1, "aurora");
        let look = crate::settings::PaneLook {
            theme_id: Some("aurora".into()),
            font: None,
        };
        let preferences = Preferences {
            pane_looks: vec![look.clone()],
            ..Default::default()
        };
        app.adopt_native_profile(other, preferences, None, &ctx);
        assert!(
            app.pane_fonts.is_empty(),
            "the old profile's fonts are gone"
        );
        assert_eq!(app.theme_overrides.len(), 1);
        assert_eq!(app.preferences_to_save().pane_looks, [look]);
        assert!(app.undo_look_change().is_none(), "nothing to undo here yet");
        let _ = std::fs::remove_dir_all(base);
    }
}
