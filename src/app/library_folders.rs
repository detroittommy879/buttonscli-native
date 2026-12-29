//! The folders of the Library ("Weather", "Seasons", "Holidays"…): the row
//! that picks one, and the lists of shaders and bundles sorted into them.
//! What belongs where is decided in `src/theme_topics.rs`.
use super::*;
use crate::theme_topics::{Folder, Topic};

/// Picks a folder; `None` shows everything. `count` says how much each one
/// holds, and empty ones are left out. Plain labels, not a drop-down: this
/// also sits in menus, where a popup cannot be clicked.
pub(super) fn folder_row(
    ui: &mut egui::Ui,
    locale: &str,
    selected: &mut Option<Folder>,
    count: impl Fn(Option<Folder>) -> usize,
) {
    wrapping_row(ui, |ui| {
        for folder in std::iter::once(None).chain(Folder::ALL.into_iter().map(Some)) {
            let count = count(folder);
            // The open folder stays, or there would be no way to see why
            // the list is empty.
            if count == 0 && folder.is_some() && folder != *selected {
                continue;
            }
            let label = folder.map_or(crate::i18n::key("All"), Folder::label);
            let label = crate::i18n::literal(locale, label);
            if ui
                .spaced_selectable_label(*selected == folder, format!("{label} {count}"))
                .help_topic("library-folders")
                .clicked()
            {
                *selected = folder;
            }
        }
    });
}

/// One theme section of the Library.
pub(super) struct ThemeSection {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) themes: Vec<usize>,
    /// Numbered versions show as one entry.
    pub(super) fold: bool,
}

/// Sorts matching themes into sections: a folder's topics; or, with every
/// folder shown, one list by date, else the user's own themes, each shipped
/// set, and the rest.
pub(super) fn theme_sections(
    locale: &str,
    themes: &[ThemeDefinition],
    matches: &[usize],
    folder: Option<Folder>,
    by_date: bool,
) -> Vec<ThemeSection> {
    use crate::theme::ThemeSource;
    let section = |id: String, label: &str, fold: bool, keep: &dyn Fn(&ThemeDefinition) -> bool| {
        ThemeSection {
            id,
            label: crate::i18n::literal(locale, label),
            themes: matches
                .iter()
                .copied()
                .filter(|&index| keep(&themes[index]))
                .collect(),
            fold,
        }
    };
    let mut sections = Vec::new();
    match folder {
        Some(Folder::Other) => sections.push(section(
            "other".into(),
            Folder::Other.label(),
            true,
            &|theme| Folder::Other.holds(&theme.topics),
        )),
        Some(folder) => {
            for topic in Topic::ALL.iter().copied().filter(|t| t.folder() == folder) {
                sections.push(section(topic.id().into(), topic.label(), true, &|theme| {
                    folder.section(&theme.topics) == Some(topic)
                }));
            }
        }
        None if by_date => {
            sections.push(section(
                "by-date".into(),
                crate::i18n::key("All themes"),
                true,
                &|_| true,
            ));
        }
        None => {
            let mine = |theme: &ThemeDefinition| theme.source == ThemeSource::Personal;
            sections.push(section(
                "mine".into(),
                crate::i18n::key("My themes"),
                true,
                &mine,
            ));
            let sets: std::collections::BTreeSet<&str> = matches
                .iter()
                .map(|&index| &themes[index])
                .filter(|theme| !mine(theme))
                .filter_map(|theme| theme.set.as_deref())
                .collect();
            for set in sets {
                // A set's name is a name: never translated.
                let mut part = section(format!("set-{set}"), "", false, &|theme| {
                    !mine(theme) && theme.set.as_deref() == Some(set)
                });
                part.label = set.to_owned();
                sections.push(part);
            }
            for (id, label, native) in [
                ("native", crate::i18n::key("Native themes"), true),
                ("legacy", crate::i18n::key("Legacy themes"), false),
            ] {
                sections.push(section(id.into(), label, false, &|theme| {
                    !mine(theme) && theme.set.is_none() && theme.native_version.is_some() == native
                }));
            }
        }
    }
    sections.retain(|section| !section.themes.is_empty());
    sections
}

/// One shader or bundle in a `folder_list`.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct ListItem {
    pub(super) name: String,
    /// ★ the user's own, ◆ built in.
    pub(super) own: bool,
    pub(super) topics: Vec<Topic>,
    pub(super) set: Option<String>,
    pub(super) current: bool,
}

/// How a `folder_list` is being looked at. Only a view, so it lives in egui
/// memory for as long as the app runs.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
struct ListView {
    folder: Option<Folder>,
    by_name: bool,
}

/// Item indices under their headings, for the folder and order shown.
/// `items` are newest first.
#[cfg(not(target_arch = "wasm32"))]
fn list_sections(
    locale: &str,
    items: &[ListItem],
    folder: Option<Folder>,
    by_name: bool,
    own_label: &str,
    built_in_label: &str,
) -> Vec<(String, Vec<usize>)> {
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&index| folder.is_none_or(|folder| folder.holds(&items[index].topics)))
        .collect();
    if by_name {
        order.sort_by_key(|&index| items[index].name.to_lowercase());
    }
    let mut sections: Vec<((u8, usize), String, Vec<usize>)> = Vec::new();
    for index in order {
        let item = &items[index];
        let (rank, label) = match folder {
            Some(folder) => match folder.section(&item.topics) {
                Some(topic) => (
                    (0, topic as usize),
                    crate::i18n::literal(locale, topic.label()),
                ),
                None => ((1, 0), crate::i18n::literal(locale, folder.label())),
            },
            None if item.own => ((0, 0), crate::i18n::literal(locale, own_label)),
            None => match &item.set {
                Some(set) => {
                    let first = items
                        .iter()
                        .position(|other| !other.own && other.set.as_ref() == Some(set));
                    ((1, first.unwrap_or(index)), set.clone())
                }
                None => ((2, 0), crate::i18n::literal(locale, built_in_label)),
            },
        };
        match sections.iter_mut().find(|(other, ..)| *other == rank) {
            Some((.., indices)) => indices.push(index),
            None => sections.push((rank, label, vec![index])),
        }
    }
    sections.sort_by_key(|(rank, ..)| *rank);
    sections
        .into_iter()
        .map(|(_, label, indices)| (label, indices))
        .collect()
}

/// Draws the tooltip of the item with this index.
#[cfg(not(target_arch = "wasm32"))]
type Hover<'a> = &'a dyn Fn(&mut egui::Ui, usize);

/// Where a `folder_list` is drawn, and what its two plain headings say.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct FolderList<'a> {
    pub(super) id: &'a str,
    pub(super) own_label: &'a str,
    pub(super) built_in_label: &'a str,
    /// Scrolls inside this height; `None` when it already sits in a scroll area.
    pub(super) height: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FolderList<'_> {
    /// Draws the folder row, the order switch and the items (newest first in
    /// `items`) under headings; returns the clicked one.
    pub(super) fn show(
        &self,
        ui: &mut egui::Ui,
        locale: &str,
        items: &[ListItem],
        hover: Option<Hover>,
    ) -> Option<usize> {
        let id = egui::Id::new(("folder-list", self.id));
        let mut view: ListView = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        folder_row(ui, locale, &mut view.folder, |folder| {
            items
                .iter()
                .filter(|item| folder.is_none_or(|folder| folder.holds(&item.topics)))
                .count()
        });
        ui.horizontal(|ui| {
            for (by_name, label) in [
                (false, crate::i18n::key("Newest first")),
                (true, crate::i18n::key("Name A–Z")),
            ] {
                if ui
                    .spaced_selectable_label(
                        view.by_name == by_name,
                        crate::i18n::literal(locale, label),
                    )
                    .help_topic("library-folders")
                    .clicked()
                {
                    view.by_name = by_name;
                }
            }
        });
        ui.data_mut(|data| data.insert_temp(id, view));
        ui.separator();
        let mut clicked = None;
        let mut contents = |ui: &mut egui::Ui| {
            for (label, indices) in list_sections(
                locale,
                items,
                view.folder,
                view.by_name,
                self.own_label,
                self.built_in_label,
            ) {
                ui.label(
                    RichText::new(format!("{label} ({})", indices.len()))
                        .small()
                        .weak(),
                );
                for index in indices {
                    let item = &items[index];
                    let mark = if item.own { "★" } else { "◆" };
                    let mut response =
                        ui.selectable_label(item.current, format!("{mark} {}", item.name));
                    if let Some(hover) = hover {
                        response = response.on_hover_ui(|ui| hover(ui, index));
                    }
                    if response.clicked() {
                        clicked = Some(index);
                    }
                }
                ui.add_space(4.0);
            }
        };
        match self.height {
            Some(height) => {
                egui::ScrollArea::vertical()
                    .id_salt(("folder-list-scroll", self.id))
                    .max_height(height)
                    // As wide as the menu, so the bar sits at its edge.
                    .auto_shrink([false, true])
                    // Or the list keeps the height egui first guessed.
                    .min_scrolled_height(height)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, contents);
            }
            None => contents(ui),
        }
        clicked
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn ids(sections: &[ThemeSection]) -> Vec<&str> {
        sections.iter().map(|section| section.id.as_str()).collect()
    }

    #[test]
    fn themes_sort_into_sets_folders_and_dates_without_losing_any() {
        let catalog = ThemeCatalog::load();
        let mut themes = catalog.all().to_vec();
        let mut own = catalog.get("april-sky").clone();
        own.id = "personal:default:april-sky".into();
        own.source = crate::theme::ThemeSource::Personal;
        themes.push(own);
        let all: Vec<usize> = (0..themes.len()).collect();
        let shown = |sections: &[ThemeSection]| {
            let mut shown: Vec<usize> = sections.iter().flat_map(|s| s.themes.clone()).collect();
            shown.sort_unstable();
            shown
        };
        // The user's copy of a set theme is theirs, not the set's.
        let sections = theme_sections("en", &themes, &all, None, false);
        assert_eq!(
            ids(&sections),
            [
                "mine",
                "set-Cozy Seasons",
                "set-Quiet Hours",
                "native",
                "legacy"
            ]
        );
        assert_eq!(sections[0].themes, [themes.len() - 1]);
        assert_eq!(sections[2].themes.len(), 105);
        assert_eq!(shown(&sections), all);
        // By date there is one list, in the order it was given.
        let sections = theme_sections("en", &themes, &all, None, true);
        assert_eq!(
            (ids(&sections), &sections[0].themes),
            (vec!["by-date"], &all)
        );
        // Each folder shows a theme once, under one topic.
        for folder in Folder::ALL {
            let inside: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&index| folder.holds(&themes[index].topics))
                .collect();
            let sections = theme_sections("en", &themes, &inside, Some(folder), false);
            assert_eq!(shown(&sections), inside, "{folder:?}");
        }
    }

    fn item(name: &str, own: bool, set: Option<&str>) -> ListItem {
        ListItem {
            name: name.into(),
            own,
            topics: crate::theme_topics::from_text(name, ""),
            set: set.map(str::to_owned),
            current: false,
        }
    }

    #[test]
    fn lists_group_by_owner_and_set_or_by_topic() {
        let items = [
            item("My rain", true, None),
            item("Snow lane", false, Some("Quiet Hours")),
            item("Big storm", false, None),
            item("After rain", false, Some("Quiet Hours")),
        ];
        let sections =
            |folder, by_name| list_sections("en", &items, folder, by_name, "Yours", "Built in");
        assert_eq!(
            sections(None, false),
            [
                ("Yours".to_owned(), vec![0]),
                ("Quiet Hours".to_owned(), vec![1, 3]),
                ("Built in".to_owned(), vec![2]),
            ]
        );
        assert_eq!(sections(None, true)[1].1, [3, 1]);
        assert_eq!(
            sections(Some(Folder::Weather), false),
            [
                ("Rain".to_owned(), vec![0, 3]),
                ("Storms".to_owned(), vec![2]),
                ("Snow and ice".to_owned(), vec![1]),
            ]
        );
        assert!(sections(Some(Folder::Space), false).is_empty());
    }
}
