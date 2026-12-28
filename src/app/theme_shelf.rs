//! "Tidy up my themes" in the Library: kept edits that can still become
//! themes, old numbered versions nothing uses, and the themes put away.
//! Putting a theme away moves its file to `themes/archive/`; nothing here
//! deletes anything.
use super::*;

#[derive(Default)]
pub(super) struct ThemeShelf {
    /// Old versions the user unticked: they stay.
    keep: std::collections::BTreeSet<String>,
    /// Put-away files (file name, theme name), read when first shown.
    away: Option<Vec<(String, String)>>,
    message: Option<String>,
}

impl ThemeShelf {
    /// The theme files changed: read the put-away list again.
    pub(super) fn reset(&mut self) {
        self.away = None;
    }
}

impl ButtonsApp {
    /// Every theme something saved or on screen names.
    fn themes_in_use(&self) -> std::collections::BTreeSet<String> {
        let prefs = &self.preferences;
        let mut used: std::collections::BTreeSet<String> = [
            &prefs.theme_id,
            &prefs.app_theme_id,
            &prefs.terminal_theme_id,
            &prefs.gradient_theme_id,
            &prefs.effects_theme_id,
        ]
        .into_iter()
        .chain(&prefs.favorite_theme_ids)
        .chain(self.theme_overrides.values())
        .chain(
            prefs
                .theme_bundles
                .iter()
                .flat_map(theme_edits::bundle_theme_ids),
        )
        .chain(
            prefs
                .tab_groups
                .groups
                .iter()
                .flat_map(|group| &group.tabs)
                .filter_map(|tab| tab.theme_id.as_ref()),
        )
        .chain(
            self.recently_closed
                .iter()
                .filter_map(|tab| tab.theme_override.as_ref()),
        )
        .chain(
            self.pending_pane_looks
                .iter()
                .flat_map(|pending| &pending.looks)
                .filter_map(|look| look.theme_id.as_ref()),
        )
        .cloned()
        .collect();
        // "Undo look change" can bring these back.
        for record in &self.look_history.records {
            let before = &record.before;
            used.extend(
                [
                    &before.theme_id,
                    &before.app_theme_id,
                    &before.terminal_theme_id,
                    &before.gradient_theme_id,
                    &before.effects_theme_id,
                ]
                .into_iter()
                .chain(before.pane_themes.values())
                .cloned(),
            );
        }
        // Kept edits go back to the theme they were made to.
        let origins: Vec<String> = self
            .themes
            .all()
            .iter()
            .filter(|theme| used.contains(&theme.id))
            .filter_map(|theme| theme.edit_of.clone())
            .collect();
        used.extend(origins);
        used
    }

    /// Numbered versions of the user's themes that nothing uses and that are
    /// not the newest of their kind, as (ID, name).
    fn unused_old_versions(&self) -> Vec<(String, String)> {
        let used = self.themes_in_use();
        let mine: Vec<&ThemeDefinition> = self
            .themes
            .all()
            .iter()
            .filter(|theme| theme.source == crate::theme::ThemeSource::Personal && !theme.is_edit())
            .collect();
        let mut newest: std::collections::BTreeMap<&str, u64> = Default::default();
        for theme in &mine {
            let (base, version) = crate::theme_browser::split_version(&theme.name);
            let newest = newest.entry(base).or_default();
            *newest = version.max(*newest);
        }
        mine.into_iter()
            .filter(|theme| {
                let (base, version) = crate::theme_browser::split_version(&theme.name);
                version < newest[base] && !used.contains(&theme.id)
            })
            .map(|theme| (theme.id.clone(), theme.name.clone()))
            .collect()
    }

    fn put_away_themes(&mut self, ids: &[String]) {
        let Some(store) = self.native_store.clone() else {
            return;
        };
        let mut moved = 0;
        let mut failed = None;
        for id in ids {
            let file_name = theme_edits::theme_file_name(id);
            match store.put_away_theme_file(&file_name) {
                Ok(()) => moved += 1,
                Err(error) => failed = Some(format!("{file_name}: {error}")),
            }
        }
        self.reload_personal_themes();
        self.theme_shelf.message = Some(match failed {
            Some(error) => format!("Could not put away {error}"),
            None => crate::i18n::formatted_literal(
                &self.locale,
                "Put away {count} themes.",
                &[("count", &moved.to_string())],
            ),
        });
    }

    fn restore_put_away_themes(&mut self, files: &[String]) {
        let Some(store) = self.native_store.clone() else {
            return;
        };
        let mut failed = None;
        for file in files {
            if let Err(error) = store.restore_theme_file(file) {
                failed = Some(error);
            }
        }
        self.reload_personal_themes();
        self.theme_shelf.message = failed.map(|error| format!("Could not bring back: {error}"));
    }

    /// Makes a kept edit an ordinary theme, in place: whatever uses it keeps
    /// using it.
    fn save_kept_edit_as_theme(&mut self, id: &str) {
        let (Some(store), Some(mut document)) = (
            self.native_store.clone(),
            self.themes.personal_document(id).cloned(),
        ) else {
            return;
        };
        crate::theme_files::clear_edit_mark(&mut document);
        let name = self.unused_theme_name(&crate::theme_files::theme_name_without_edit(&document));
        document["metadata"]["name"] = json!(name);
        let result = self
            .unchanged_theme_digest(&store, id)
            .and_then(|expected| {
                let bytes = crate::theme_files::encoded_theme(&mut document)?;
                let file_name = theme_edits::theme_file_name(id);
                crate::theme_files::replace_theme_file(&store, &file_name, &bytes, Some(expected))
            });
        self.theme_shelf.message = Some(match result {
            Ok(_) => format!("Saved {name}"),
            Err(error) => format!("Save failed: {error}"),
        });
        // The editor may have the edits open: it must see the theme now.
        if self.theme_editor.source_id() == Some(id) && !self.theme_draft_edited() {
            self.discard_theme_editor_session();
        }
        self.reload_personal_themes();
    }

    pub(super) fn theme_shelf_section(&mut self, ui: &mut egui::Ui) {
        if self.native_store.is_none() {
            return;
        }
        let mut put_away = Vec::new();
        let mut restore = Vec::new();
        let mut save_edit = None;
        egui::CollapsingHeader::new(crate::ui_text::spaced_text(
            ui,
            crate::i18n::literal(&self.locale, "Tidy up my themes"),
        ))
        .id_salt("theme-shelf")
        .default_open(false)
        .show(ui, |ui| {
            let old = self.unused_old_versions();
            let edits: Vec<(String, String)> = self
                .themes
                .all()
                .iter()
                // An empty origin is a bundle's own copy of an old look.
                .filter(|theme| theme.edit_of.as_deref().is_some_and(|of| !of.is_empty()))
                .map(|theme| (theme.id.clone(), theme.name.clone()))
                .collect();
            let away = self
                .theme_shelf
                .away
                .get_or_insert_with(|| {
                    self.native_store
                        .as_ref()
                        .map(NativeStore::put_away_themes)
                        .unwrap_or_default()
                })
                .clone();

            ui.spaced_label(
                RichText::new(crate::i18n::formatted_literal(
                    &self.locale,
                    "Old versions nothing uses ({count})",
                    &[("count", &old.len().to_string())],
                ))
                .strong(),
            );
            if old.is_empty() {
                ui.spaced_weak(crate::i18n::literal(&self.locale, "None. Nothing to tidy up."));
            } else {
                ui.spaced_weak(crate::i18n::literal(
                    &self.locale,
                    "Each has a newer version. Putting them away hides them; you can bring them back below.",
                ));
                wrapping_row(ui, |ui| {
                    for (id, name) in &old {
                        let mut away = !self.theme_shelf.keep.contains(id);
                        if ui.spaced_checkbox(&mut away, name).changed() {
                            if away {
                                self.theme_shelf.keep.remove(id);
                            } else {
                                self.theme_shelf.keep.insert(id.clone());
                            }
                        }
                    }
                });
                let picked: Vec<String> = old
                    .iter()
                    .map(|(id, _)| id.clone())
                    .filter(|id| !self.theme_shelf.keep.contains(id))
                    .collect();
                let label = crate::i18n::formatted_literal(
                    &self.locale,
                    "Put away {count}",
                    &[("count", &picked.len().to_string())],
                );
                if ui
                    .add_enabled(!picked.is_empty(), crate::ui_text::button(ui, label))
                    .clicked()
                {
                    put_away = picked;
                }
            }

            if !edits.is_empty() {
                ui.add_space(8.0);
                ui.spaced_label(
                    RichText::new(crate::i18n::formatted_literal(
                        &self.locale,
                        "Changes not saved as themes ({count})",
                        &[("count", &edits.len().to_string())],
                    ))
                    .strong(),
                );
                ui.spaced_weak(crate::i18n::literal(
                    &self.locale,
                    "Kept while something uses them, and for 30 days after that.",
                ));
                for (id, name) in &edits {
                    ui.push_id(id, |ui| {
                        wrapping_row(ui, |ui| {
                            ui.spaced_label(name);
                            if ui
                                .spaced_small_button(crate::i18n::literal(
                                    &self.locale,
                                    "Save as theme",
                                ))
                                .clicked()
                            {
                                save_edit = Some(id.clone());
                            }
                        });
                    });
                }
            }

            if !away.is_empty() {
                ui.add_space(8.0);
                ui.spaced_label(
                    RichText::new(crate::i18n::formatted_literal(
                        &self.locale,
                        "Put away ({count})",
                        &[("count", &away.len().to_string())],
                    ))
                    .strong(),
                );
                wrapping_row(ui, |ui| {
                    for (file, name) in &away {
                        if ui
                            .spaced_small_button(crate::i18n::formatted_literal(
                                &self.locale,
                                "Bring back {name}",
                                &[("name", name)],
                            ))
                            .clicked()
                        {
                            restore.push(file.clone());
                        }
                    }
                });
                if away.len() > 1
                    && ui
                        .spaced_button(crate::i18n::literal(&self.locale, "Bring back all"))
                        .clicked()
                {
                    restore = away.iter().map(|(file, _)| file.clone()).collect();
                }
            }
            if let Some(message) = &self.theme_shelf.message {
                ui.spaced_label(message);
            }
        });
        if !put_away.is_empty() {
            self.put_away_themes(&put_away);
        }
        if !restore.is_empty() {
            self.restore_put_away_themes(&restore);
        }
        if let Some(id) = save_edit {
            self.save_kept_edit_as_theme(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidying_hides_only_unused_old_versions_and_brings_them_back() {
        let base = std::env::temp_dir().join(format!(
            "buttonscli-theme-shelf-{}-{:x}",
            std::process::id(),
            fastrand::u64(..)
        ));
        let store = NativeStore::open(
            crate::storage::paths::NativeDataRoot(base.join("native")),
            base.join("legacy"),
        )
        .unwrap();
        // Files as earlier versions left them: no mark, numbered names.
        let theme = ThemeCatalog::load().get("aurora").clone();
        for name in ["Pur", "Pur v2", "Pur v3", "Pur v4", "Solo"] {
            let mut document = crate::theme_files::document_from_theme(&theme, name);
            let file = crate::theme_files::suggested_file_name(name);
            crate::theme_files::save_theme_document(&store, &file, name, &mut document).unwrap();
        }
        let mut app = ButtonsApp::empty(Preferences::default());
        app.native_store = Some(store);
        app.reload_personal_themes();
        app.preferences.favorite_theme_ids = vec!["personal:default:pur-v2".into()];
        let old = app.unused_old_versions();
        let names: Vec<&str> = old.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(
            names,
            ["Pur v3", "Pur"],
            "not the favorite, newest or only one"
        );

        let ids: Vec<String> = old.into_iter().map(|(id, _)| id).collect();
        app.put_away_themes(&ids);
        assert!(ids.iter().all(|id| !app.known_theme(id)));
        assert!(app.known_theme("personal:default:pur-v2"));
        let away = app.native_store.as_ref().unwrap().put_away_themes();
        assert_eq!(away.len(), 2);
        let files: Vec<String> = away.into_iter().map(|(file, _)| file).collect();
        app.restore_put_away_themes(&files);
        assert!(ids.iter().all(|id| app.known_theme(id)), "same IDs again");
        let _ = std::fs::remove_dir_all(base);
    }
}
