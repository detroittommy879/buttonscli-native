//! What a look is about, for the Library's folders: "Weather" holds Rain,
//! Storms, Snow and Sky, and so on. Shipped sets say it in the theme file
//! (`metadata.topics`); for everything else the name decides, or the
//! description when the name says nothing. Nothing here is saved.
use crate::i18n::key;
#[cfg(not(target_arch = "wasm32"))]
use crate::theme::ThemeDefinition;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Folder {
    Weather,
    Seasons,
    Holidays,
    Nature,
    Cozy,
    Shapes,
    Space,
    Retro,
    Neon,
    Classics,
    Other,
}

impl Folder {
    pub(crate) const ALL: [Self; 11] = [
        Self::Weather,
        Self::Seasons,
        Self::Holidays,
        Self::Nature,
        Self::Cozy,
        Self::Shapes,
        Self::Space,
        Self::Retro,
        Self::Neon,
        Self::Classics,
        Self::Other,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Weather => key("Weather"),
            Self::Seasons => key("Seasons"),
            Self::Holidays => key("Holidays"),
            Self::Nature => key("Nature"),
            Self::Cozy => key("Cozy"),
            Self::Shapes => key("Shapes"),
            Self::Space => key("Space"),
            Self::Retro => key("Retro"),
            Self::Neon => key("Neon and party"),
            Self::Classics => key("Classic color schemes"),
            Self::Other => key("Everything else"),
        }
    }

    /// Whether something about `topics` belongs in this folder.
    pub(crate) fn holds(self, topics: &[Topic]) -> bool {
        self.section(topics).is_some() || (self == Self::Other && topics.is_empty())
    }

    /// The part of this folder it is listed under: its first topic here.
    pub(crate) fn section(self, topics: &[Topic]) -> Option<Topic> {
        topics.iter().copied().find(|topic| topic.folder() == self)
    }
}

/// One table: the variant, its ID in theme files, its folder, its label and
/// the words that suggest it.
macro_rules! topics {
    ($($topic:ident $id:literal $folder:ident key($label:literal) [$($word:literal)*])*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) enum Topic { $($topic),* }

        impl Topic {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$topic),*];

            pub(crate) fn id(self) -> &'static str {
                match self { $(Self::$topic => $id),* }
            }

            pub(crate) fn folder(self) -> Folder {
                match self { $(Self::$topic => Folder::$folder),* }
            }

            pub(crate) fn label(self) -> &'static str {
                match self { $(Self::$topic => key($label)),* }
            }

            fn words(self) -> &'static [&'static str] {
                match self { $(Self::$topic => &[$($word),*]),* }
            }
        }
    };
}

topics! {
    Rain "rain" Weather key("Rain") ["rain" "rainy" "raindrops" "drizzle" "downpour" "monsoon" "umbrella" "umbrellas"]
    Storms "storms" Weather key("Storms") ["storm" "storms" "stormy" "thunder" "thunderstorm" "thunderhead" "lightning" "tempest" "hurricane" "badstormsonmars1"]
    Snow "snow" Weather key("Snow and ice") ["snow" "snowy" "snowfall" "snowfield" "snowflake" "snowflakes" "blizzard" "frost" "frosted" "frozen" "ice" "icy" "icicle" "glacier" "glacial" "flurry" "flurries"]
    Sky "sky" Weather key("Sky and clouds") ["sky" "skies" "cloud" "clouds" "cumulus" "fog" "foggy" "mist" "misty" "aurora" "sunrise" "sunset" "wind" "windy" "gusts" "rainbow"]
    Spring "spring" Seasons key("Spring") ["spring" "blossom" "blossoms" "tulip" "tulips" "petal" "petals" "cherry" "april"]
    Summer "summer" Seasons key("Summer") ["summer" "beach" "beachball" "popsicle" "tropical" "palm" "palms" "sunflower"]
    Fall "fall" Seasons key("Fall") ["autumn" "autumnfallingleaves" "harvest" "maple" "october" "november" "leaves"]
    Winter "winter" Seasons key("Winter") ["winter" "wintry" "solstice" "december"]
    NewYear "new-year" Holidays key("New Year") ["countdown"]
    Valentines "valentines" Holidays key("Valentine's Day") ["valentine" "valentines" "hearts"]
    StPatricks "st-patricks" Holidays key("St. Patrick's Day") ["shamrock" "shamrocks" "leprechaun"]
    Easter "easter" Holidays key("Easter") ["easter"]
    FourthOfJuly "fourth-of-july" Holidays key("Fourth of July") ["fireworks"]
    Halloween "halloween" Holidays key("Halloween") ["halloween" "hallows" "hallowmas" "pumpkin" "pumpkins" "jack-o" "spooky" "witch" "witches" "vampire" "ghosts" "haunted"]
    Thanksgiving "thanksgiving" Holidays key("Thanksgiving") ["thanksgiving" "turkey"]
    Christmas "christmas" Holidays key("Christmas") ["christmas" "xmas" "yuletide" "santa" "sleigh" "gingerbread" "reindeer"]
    JewishHolidays "jewish-holidays" Holidays key("Jewish holidays") ["hanukkah" "purim" "passover" "sukkot"]
    MuslimHolidays "muslim-holidays" Holidays key("Muslim holidays") ["ramadan" "eid"]
    WorldHolidays "world-holidays" Holidays key("World holidays") ["diwali" "holi" "kwanzaa" "mardi"]
    FamilyDays "family-days" Holidays key("Family days") ["birthday"]
    Water "water" Nature key("Water") ["water" "waters" "ocean" "sea" "tide" "tidal" "reef" "coral" "underwater" "lagoon" "lake" "river" "surf" "swell" "swim" "pelagic" "abyssal" "deep-sea" "marina" "harbor"]
    Land "land" Nature key("Land and plants") ["forest" "pines" "garden" "meadow" "mountain" "mountains" "desert" "dune" "dunes" "canyon" "moss" "jungle" "bamboo" "wheat" "grove" "prairie" "volcanic" "lava" "magma"]
    Animals "animals" Nature key("Animals") ["cat" "cats" "kitty" "whiskers" "bunny" "bird" "birds" "fish" "koi" "jellyfish" "butterfly" "butterflies" "firefly" "fireflies" "penguin" "owl" "fox" "wolf" "bee" "bees" "beehive"]
    CozyDays "cozy" Cozy key("Cozy") ["cozy" "hearth" "coffee" "latte" "candle" "candles" "fireplace" "campfire" "tea" "cocoa"]
    Patterns "shapes" Shapes key("Shapes and patterns") ["geometry" "geometric" "geometryflow" "geometryflow2" "hexagon" "hexagons" "hexagonal" "hex" "triangle" "triangles" "trapezoid" "cube" "cubes" "isometric" "mandala" "lattice" "kaleidoscope" "tiles" "grid" "spiral" "polygon" "polygons" "circles" "contours" "prism"]
    SpaceSky "space" Space key("Space") ["space" "star" "stars" "starfield" "galaxy" "galactic" "cosmic" "cosmos" "nebula" "orbit" "orbits" "orrery" "planet" "planets" "moon" "lunar" "astral" "eclipse" "comet" "comets" "constellations" "sidereal" "mars"]
    RetroScreens "retro" Retro key("Retro and TV") ["retro" "crt" "80s" "90s" "1980s" "atari" "commodore" "retrocommodore5panes" "arcade" "vhs" "ntsc" "analog" "analogtvch3" "television" "televisionfun" "tv" "channel" "channels" "vaporwave" "synthwave" "oscilloscope" "phosphor" "amiga" "dos"]
    NeonParty "neon" Neon key("Neon and party") ["neon" "disco" "rave" "circus" "clown" "carnival" "bubble" "bubbles" "prismatic" "hyperspace" "candy" "diabetescandy" "acid" "giallo" "cyberpunk" "cyber" "waveform" "waveforms" "pur" "party" "miami"]
    Palettes "classics" Classics key("Classic color schemes") ["gogh" "monokai" "solarized" "gruvbox" "dracula" "nord"]
}

/// Topics a text mentions, in the table's order.
fn mentioned(text: &str) -> Vec<Topic> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let says = |word: &str| {
        if let Some((first, second)) = word.split_once('-') {
            words.windows(2).any(|pair| pair == [first, second])
        } else {
            words.contains(&word)
        }
    };
    Topic::ALL
        .iter()
        .copied()
        .filter(|topic| topic.words().iter().any(|word| says(word)))
        .collect()
}

/// What something is about, from its name, else from its description.
pub(crate) fn from_text(name: &str, description: &str) -> Vec<Topic> {
    let named = mentioned(name);
    if named.is_empty() {
        mentioned(description)
    } else {
        named
    }
}

/// Topics of a theme file: its own `metadata.topics` when it has any this
/// app knows, else what its name or description says.
pub(crate) fn of_document(
    metadata: &serde_json::Value,
    name: &str,
    description: &str,
) -> Vec<Topic> {
    let own: Vec<Topic> = metadata["topics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str())
        .filter_map(|id| Topic::ALL.iter().copied().find(|topic| topic.id() == id))
        .collect();
    if own.is_empty() {
        from_text(name, description)
    } else {
        own
    }
}

/// Topics of a bundle: what its name says, else what at least half of its
/// panes' themes are about.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn of_bundle<'a>(
    bundle: &crate::settings::ThemeBundle,
    theme: impl Fn(&str) -> Option<&'a ThemeDefinition>,
) -> Vec<Topic> {
    // "Cozy Seasons / Jewish holidays": the set's name says nothing.
    let name = bundle.name.rsplit(" / ").next().unwrap_or_default();
    let named = mentioned(name);
    if !named.is_empty() {
        return named;
    }
    let looks: Vec<_> = bundle
        .panes
        .iter()
        .filter_map(|pane| theme(pane.theme_id.as_deref()?))
        .collect();
    Topic::ALL
        .iter()
        .copied()
        .filter(|topic| {
            let count = looks
                .iter()
                .filter(|look| look.topics.contains(topic))
                .count();
            count > 0 && count * 2 >= looks.len()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ThemeCatalog, BUNDLED_THEME_JSON};

    #[test]
    fn names_decide_and_descriptions_only_help_nameless_looks() {
        assert_eq!(from_text("Snowfall v3", "warm autumn"), [Topic::Snow]);
        assert_eq!(from_text("Untitled", "Warm autumn light"), [Topic::Fall]);
        assert_eq!(from_text("Jack-O Lane", ""), [Topic::Halloween]);
        // Whole words: a brain is not rain, a price is not ice.
        assert!(from_text("Brain Price", "").is_empty());
        assert!(Folder::Other.holds(&[]));
        assert!(!Folder::Weather.holds(&[]));
    }

    #[test]
    fn a_theme_file_can_name_its_topics_and_unknown_ones_are_ignored() {
        let metadata = serde_json::json!({"topics": ["winter", "from-the-future", "snow"]});
        let topics = of_document(&metadata, "Summer Rain", "");
        assert_eq!(topics, [Topic::Winter, Topic::Snow]);
        assert_eq!(Folder::Weather.section(&topics), Some(Topic::Snow));
        assert_eq!(Folder::Seasons.section(&topics), Some(Topic::Winter));
        let metadata = serde_json::json!({"topics": ["from-the-future"]});
        assert_eq!(of_document(&metadata, "Summer", ""), [Topic::Summer]);
    }

    #[test]
    fn topic_ids_are_unique_and_every_folder_has_shipped_themes() {
        let ids: std::collections::BTreeSet<_> = Topic::ALL.iter().map(|t| t.id()).collect();
        assert_eq!(ids.len(), Topic::ALL.len());
        let catalog = ThemeCatalog::load();
        for folder in Folder::ALL {
            let count = catalog
                .all()
                .iter()
                .filter(|theme| folder.holds(&theme.topics))
                .count();
            println!("{folder:?}: {count}");
            assert!(count >= 5, "{folder:?} has only {count} themes");
        }
    }

    #[test]
    fn every_topic_and_set_in_a_shipped_file_is_known() {
        for (id, json) in BUNDLED_THEME_JSON {
            let document: serde_json::Value = serde_json::from_str(json).unwrap();
            let metadata = &document["metadata"];
            for topic in metadata["topics"].as_array().into_iter().flatten() {
                assert!(
                    Topic::ALL.iter().any(|t| Some(t.id()) == topic.as_str()),
                    "{id}: unknown topic {topic}"
                );
            }
            assert_eq!(
                metadata["set"].is_string(),
                metadata["topics"].is_array(),
                "{id}: a set theme names its topics too"
            );
        }
    }
}
