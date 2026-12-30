use serde::{Deserialize, Serialize};

use crate::theme::ThemeDefinition;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ThemeSort {
    #[default]
    Name,
    NameDescending,
    FavoritesFirst,
    NativeVersion,
    NewestFirst,
    OldestFirst,
}

impl ThemeSort {
    pub(crate) const ALL: [Self; 6] = [
        Self::Name,
        Self::NameDescending,
        Self::NewestFirst,
        Self::OldestFirst,
        Self::FavoritesFirst,
        Self::NativeVersion,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Name => crate::i18n::key("Name A–Z"),
            Self::NameDescending => crate::i18n::key("Name Z–A"),
            Self::NewestFirst => crate::i18n::key("Newest first"),
            Self::OldestFirst => crate::i18n::key("Oldest first"),
            Self::FavoritesFirst => crate::i18n::key("Favorites first"),
            Self::NativeVersion => crate::i18n::key("Native version (newest first)"),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ThemeCollection {
    #[default]
    All,
    Native,
    Legacy,
}

impl ThemeCollection {
    pub(crate) const ALL: [Self; 3] = [Self::All, Self::Native, Self::Legacy];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::key("All collections"),
            Self::Native => crate::i18n::key("Native themes"),
            Self::Legacy => crate::i18n::key("Legacy themes"),
        }
    }
}

/// "Snow v3" → ("Snow", 3); a name without a number is version 0.
pub(crate) fn split_version(name: &str) -> (&str, u64) {
    name.rsplit_once(" v")
        .and_then(|(base, version)| version.parse().ok().map(|version| (base, version)))
        .unwrap_or((name, 0))
}

/// One Library entry: a theme, and how many other versions of it ("Snow",
/// "Snow v2"…) are folded behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) index: usize,
    pub(crate) folded: usize,
}

/// Folds numbered versions of the same theme into one entry: the theme in
/// use (`current`) if it is one of them, else the newest. Families in
/// `open` stay unfolded. The order of `indices` is kept.
pub(crate) fn fold_versions(
    themes: &[ThemeDefinition],
    indices: &[usize],
    current: &str,
    open: &std::collections::BTreeSet<String>,
) -> Vec<Entry> {
    let mut families: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    for &index in indices {
        families
            .entry(split_version(&themes[index].name).0)
            .or_default()
            .push(index);
    }
    let shown = |family: &[usize]| {
        family
            .iter()
            .copied()
            .find(|&index| themes[index].id == current)
            .or_else(|| {
                family
                    .iter()
                    .copied()
                    .max_by_key(|&index| split_version(&themes[index].name).1)
            })
    };
    indices
        .iter()
        .filter_map(|&index| {
            let base = split_version(&themes[index].name).0;
            let family = &families[base];
            let first = shown(family) == Some(index);
            (first || open.contains(base)).then_some(Entry {
                index,
                folded: if first { family.len() - 1 } else { 0 },
            })
        })
        .collect()
}

pub(crate) fn matches(
    themes: &[ThemeDefinition],
    search: &str,
    collection: ThemeCollection,
    sort: ThemeSort,
    favorites: &[String],
) -> Vec<usize> {
    let needle = search.trim().to_lowercase();
    let mut result: Vec<_> = themes
        .iter()
        .enumerate()
        .filter(|(_, theme)| {
            if theme.id.starts_with("preview:") || theme.is_edit() {
                return false;
            }
            let native = theme.native_version.is_some();
            (collection == ThemeCollection::All
                || native == (collection == ThemeCollection::Native))
                && (needle.is_empty()
                    || [&theme.name, &theme.id, &theme.description]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&needle)))
        })
        .map(|(index, _)| index)
        .collect();
    result.sort_by(|&a, &b| {
        let a = &themes[a];
        let b = &themes[b];
        let name_order = || {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        };
        match sort {
            ThemeSort::Name => name_order(),
            ThemeSort::NameDescending => name_order().reverse(),
            ThemeSort::NewestFirst => b.saved_at.cmp(&a.saved_at).then_with(name_order),
            // Themes without a date go last in both directions.
            ThemeSort::OldestFirst => a
                .saved_at
                .is_none()
                .cmp(&b.saved_at.is_none())
                .then_with(|| a.saved_at.cmp(&b.saved_at))
                .then_with(name_order),
            ThemeSort::FavoritesFirst => favorites
                .contains(&b.id)
                .cmp(&favorites.contains(&a.id))
                .then_with(name_order),
            ThemeSort::NativeVersion => b
                .native_version
                .cmp(&a.native_version)
                .then_with(name_order),
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeCatalog;

    #[test]
    fn numbered_versions_fold_behind_the_newest_or_the_one_in_use() {
        let catalog = ThemeCatalog::load();
        let themes: Vec<_> = ["Snow", "Rain v2", "Snow v10", "Snow v9", "Vivid"]
            .into_iter()
            .map(|name| {
                let mut theme = catalog.get("aurora").clone();
                theme.id = name.into();
                theme.name = name.into();
                theme
            })
            .collect();
        let entry = |index, folded| Entry { index, folded };
        let mut open = std::collections::BTreeSet::new();
        assert_eq!(
            fold_versions(&themes, &[0, 1, 2, 3, 4], "", &open),
            [entry(1, 0), entry(2, 2), entry(4, 0)]
        );
        assert_eq!(
            fold_versions(&themes, &[0, 1, 2, 3, 4], "Snow v9", &open),
            [entry(1, 0), entry(3, 2), entry(4, 0)]
        );
        open.insert("Snow".into());
        assert_eq!(fold_versions(&themes, &[0, 1, 2, 3, 4], "", &open).len(), 5);
    }

    #[test]
    fn collection_filter_sort_and_search_preserve_theme_identity() {
        let catalog = ThemeCatalog::load();
        let mut native = catalog.get("aurora").clone();
        native.id = "personal:next".into();
        native.name = "Z new native".into();
        native.native_version = Some(2);
        let mut preview = native.clone();
        preview.id = "preview:default:draft".into();
        let themes = vec![
            catalog.get("basic2").clone(),
            native,
            catalog.get("aurora").clone(),
            preview,
        ];
        assert_eq!(
            matches(&themes, "", ThemeCollection::Legacy, ThemeSort::Name, &[]),
            vec![0]
        );
        assert_eq!(
            matches(
                &themes,
                "",
                ThemeCollection::Native,
                ThemeSort::NativeVersion,
                &[]
            ),
            vec![1, 2]
        );
        assert_eq!(
            matches(&themes, "NEXT", ThemeCollection::All, ThemeSort::Name, &[]),
            vec![1]
        );
        let sorted = matches(
            &themes,
            "",
            ThemeCollection::All,
            ThemeSort::FavoritesFirst,
            &[themes[1].id.clone()],
        );
        assert_eq!(sorted[0], 1);
        let ascending = matches(&themes, "", ThemeCollection::All, ThemeSort::Name, &[]);
        let descending = matches(
            &themes,
            "",
            ThemeCollection::All,
            ThemeSort::NameDescending,
            &[],
        );
        assert_eq!(ascending.into_iter().rev().collect::<Vec<_>>(), descending);
        let mut dated = themes[..3].to_vec();
        dated[0].saved_at = Some("2026-10-07T19:10:00.000Z".into());
        dated[1].saved_at = None;
        dated[2].saved_at = Some("2026-12-26T00:45:00.000Z".into());
        let by = |sort| matches(&dated, "", ThemeCollection::All, sort, &[]);
        assert_eq!(by(ThemeSort::NewestFirst), [2, 0, 1]);
        assert_eq!(by(ThemeSort::OldestFirst), [0, 2, 1]);
    }
}
