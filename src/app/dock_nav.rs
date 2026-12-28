//! Experimental: folder navigation in the left panel. Up/Back/Home buttons,
//! and a button for each folder in the focused terminal's last listing
//! (`ls`, `dir`). Both are off until turned on in Settings → Experimental.
//!
//! Folders are read from the screen, never from the disk, so this also
//! works over SSH. A listing counts until a later `cd` on screen, and
//! full-screen programs (alternate screen) never get folder buttons.
use super::*;

/// At most this many folder buttons.
const MAX_FOLDERS: usize = 40;
const LIST_COMMANDS: [&str; 10] = [
    "ls",
    "ll",
    "la",
    "l",
    "dir",
    "gci",
    "get-childitem",
    "eza",
    "exa",
    "lsd",
];
const MOVE_COMMANDS: [&str; 6] = ["cd", "cd..", "pushd", "popd", "z", "set-location"];

/// A prompt line split at its last prompt mark: the prompt itself (up to
/// and including the mark) and the command typed after it, if any.
fn prompt_parts(row: &str) -> Option<(&str, &str)> {
    let end = row.rfind(['>', '$', '#', '%', '❯'])?;
    let mark = row[end..].chars().next()?;
    let split = end + mark.len_utf8();
    Some((&row[..split], row[split..].trim()))
}

/// The command typed on a prompt line: the text after the last prompt mark.
fn typed_command(row: &str) -> Option<&str> {
    prompt_parts(row)
        .map(|(_, command)| command)
        .filter(|command| !command.is_empty())
}

/// The parts of a command line run one after another (`a && b; c`).
fn segments(command: &str) -> impl Iterator<Item = &str> {
    command
        .split("&&")
        .flat_map(|part| part.split("||"))
        .flat_map(|part| part.split(';'))
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

/// The words of one command, without `sudo`/`command`-style prefixes and a
/// leading backslash (`\ls` skips aliases), and without anything piped on.
fn command_words(segment: &str) -> Vec<&str> {
    let before_pipe = segment.split('|').next().unwrap_or_default();
    let mut words: Vec<&str> = before_pipe.split_whitespace().collect();
    while words.first().is_some_and(|word| {
        ["sudo", "doas", "command", "builtin", "nocorrect", "noglob"]
            .iter()
            .any(|prefix| word.eq_ignore_ascii_case(prefix))
    }) {
        words.remove(0);
    }
    if let Some(first) = words.first_mut() {
        *first = first.trim_start_matches('\\');
    }
    words
}

fn is_one_of(word: Option<&&str>, known: &[&str]) -> bool {
    word.is_some_and(|word| known.iter().any(|known| word.eq_ignore_ascii_case(known)))
}

/// Which folder a listing command listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ListingDir {
    /// The current folder.
    Here,
    /// One other folder (`ls src`): buttons cd into `src/<name>`.
    Path(String),
    /// Several folders or a pattern: names alone cannot tell where they are.
    Unknown,
}

/// The listing a command line runs, if its last part is a listing command
/// (`cd src && ls` counts; `ls | wc -l` does not, nothing is listed).
fn listing_command(command: &str) -> Option<ListingDir> {
    let last = segments(command).last()?;
    let words = command_words(last);
    if !is_one_of(words.first(), &LIST_COMMANDS) {
        return None;
    }
    if last.contains('|')
        && !last.split('|').skip(1).all(|piped| {
            ["more", "less", "head", "tail"]
                .contains(&piped.split_whitespace().next().unwrap_or_default())
        })
    {
        return None;
    }
    let paths: Vec<&str> = words[1..]
        .iter()
        .copied()
        .filter(|word| !word.starts_with('-'))
        .collect();
    Some(match paths.as_slice() {
        [] => ListingDir::Here,
        [path] if *path == "." || *path == "./" => ListingDir::Here,
        [path] if !path.contains(['*', '?', '[', '{', '$', '`']) => {
            ListingDir::Path(path.trim_matches(['"', '\'']).to_owned())
        }
        _ => ListingDir::Unknown,
    })
}

/// True when a command line changes the folder (`cd`, `pushd`, also after `&&`).
fn moves_folder(command: &str) -> bool {
    segments(command).any(|segment| is_one_of(command_words(segment).first(), &MOVE_COMMANDS))
}

/// A word like `10:03`, `10:03:44` or `10:03:44.123456789`.
fn is_time(word: &str) -> bool {
    let mut parts = word.splitn(2, ':');
    let hours = parts.next().unwrap_or_default();
    let Some(rest) = parts.next() else {
        return false;
    };
    let minutes = rest.split(':').next().unwrap_or_default();
    (1..=2).contains(&hours.len())
        && hours.bytes().all(|b| b.is_ascii_digit())
        && minutes.len() == 2
        && minutes.bytes().all(|b| b.is_ascii_digit())
        && rest
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b':' || b == b'.')
}

fn all_digits(word: &str, lengths: std::ops::RangeInclusive<usize>) -> bool {
    lengths.contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit())
}

/// The name in a Unix long listing row: everything after its time (`17:31`),
/// or after its year in `Dec  2  2025` form, plus an optional `+0000` zone.
/// Works for `ls -l` with any `--time-style`, `eza -l` and `lsd -l`.
fn unix_long_name(row: &str) -> Option<&str> {
    let mut words = Vec::new();
    let mut rest = row;
    let mut offset = 0;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        let len = rest[start..]
            .find(char::is_whitespace)
            .unwrap_or(rest.len() - start);
        words.push((offset + start, &rest[start..start + len]));
        offset += start + len;
        rest = &row[offset..];
    }
    let date_end = (3..words.len()).find(|&index| {
        let word = words[index].1;
        is_time(word)
            || (all_digits(word, 4..=4)
                && all_digits(words[index - 1].1, 1..=2)
                && words[index - 2].1.chars().all(char::is_alphabetic))
    })?;
    let mut name_at = date_end + 1;
    if words.get(name_at).is_some_and(|(_, word)| {
        word.len() == 5
            && (word.starts_with('+') || word.starts_with('-'))
            && all_digits(&word[1..], 4..=4)
    }) {
        name_at += 1;
    }
    let (start, _) = *words.get(name_at)?;
    Some(row[start..].trim())
}

/// A folder named by one row of a long listing, if it is one.
fn long_listing_folder(row: &str) -> Option<String> {
    // cmd `dir`: "11/12/2026  10:03 AM    <DIR>          src".
    if let Some((_, name)) = row.split_once("<DIR>") {
        return Some(name.trim().to_owned());
    }
    let mode = row.split_whitespace().next()?;
    let is_mode = |allowed: &str| mode.chars().all(|c| allowed.contains(c));
    // `ls -l` / `eza -l`: "drwxr-xr-x links owner group size date name".
    if mode.len() >= 10 && mode.starts_with('d') && is_mode("drwxsStT-+.@") {
        return unix_long_name(row).map(str::to_owned);
    }
    // PowerShell: "d----- date time [AM] name".
    if !((5..=6).contains(&mode.len()) && mode.starts_with('d') && is_mode("darhsl-")) {
        return None;
    }
    let meridiem = row
        .split_whitespace()
        .nth(3)
        .is_some_and(|word| word == "AM" || word == "PM");
    let skip = if meridiem { 4 } else { 3 };
    let mut rest = row.trim_start();
    for _ in 0..skip {
        let end = rest.find(char::is_whitespace)?;
        rest = rest[end..].trim_start();
    }
    Some(rest.trim().to_owned())
}

/// The newest listing on screen: the rows its output may use and what it
/// listed. `None` when its command scrolled off (or there is none).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Listing {
    /// First output row.
    pub(super) start: usize,
    /// One past the last output row: the next prompt with the same prompt
    /// text, so later output (`docker ps`, `git log`) never adds folders.
    pub(super) end: usize,
    pub(super) dir: ListingDir,
}

pub(super) fn newest_listing(rows: &[(String, Vec<bool>)]) -> Option<Listing> {
    let (row, dir, prompt) = rows.iter().enumerate().rev().find_map(|(row, (text, _))| {
        let (prompt, command) = prompt_parts(text)?;
        listing_command(command).map(|dir| (row, dir, prompt.trim()))
    })?;
    let start = row + 1;
    let end = rows[start..]
        .iter()
        .position(|(text, _)| !prompt.is_empty() && text.trim_start().starts_with(prompt))
        .map_or(rows.len(), |offset| start + offset);
    Some(Listing { start, end, dir })
}

/// The folder the newest listing on screen listed.
pub(super) fn listing_dir(rows: &[(String, Vec<bool>)]) -> ListingDir {
    newest_listing(rows).map_or(ListingDir::Here, |listing| listing.dir)
}

/// Folder names in the newest listing on screen. `rows` are the displayed
/// lines with a flag per character for folder-colored cells.
pub(super) fn listed_folders(rows: &[(String, Vec<bool>)]) -> Vec<String> {
    let listing = newest_listing(rows);
    if listing
        .as_ref()
        .is_some_and(|listing| listing.dir == ListingDir::Unknown)
    {
        return Vec::new();
    }
    // A long listing scrolls its command off the screen. Then only rows
    // shaped like a long listing count: other programs print blue text too.
    let (start, end, by_color) = match &listing {
        Some(listing) => (listing.start, listing.end, true),
        None => (0, rows.len(), false),
    };
    let moved = rows[start..]
        .iter()
        .any(|(text, _)| typed_command(text).is_some_and(moves_folder));
    if moved {
        return Vec::new();
    }
    let mut folders: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let name = name.trim().trim_end_matches(['/', '\\']);
        let usable = !name.is_empty()
            && name != "."
            && name != ".."
            && !name.chars().any(char::is_control)
            && !folders.iter().any(|known| known == name);
        if usable && folders.len() < MAX_FOLDERS {
            folders.push(name.to_owned());
        }
    };
    for (text, colored) in &rows[start..end] {
        if let Some(name) = long_listing_folder(text) {
            add(&name);
            continue;
        }
        if !by_color {
            continue;
        }
        // `ls --color`: each run of folder-colored characters is one name.
        let chars: Vec<char> = text.chars().collect();
        let mut start = None;
        for index in 0..=chars.len() {
            let on = colored.get(index).copied().unwrap_or(false) && index < chars.len();
            match (on, start) {
                (true, None) => start = Some(index),
                (false, Some(from)) => {
                    add(&chars[from..index].iter().collect::<String>());
                    start = None;
                }
                _ => {}
            }
        }
        // `ls -F` / `ls -p` without colors: names end in a slash.
        if !colored.contains(&true) {
            for word in text.split_whitespace() {
                if word.len() > 1 && word.ends_with('/') {
                    add(word);
                }
            }
        }
    }
    folders
}

/// `cd` into folder `name` of a listing of `dir`; see [`cd_command`].
pub(super) fn folder_cd_command(dir: &ListingDir, name: &str) -> Option<String> {
    let ListingDir::Path(dir) = dir else {
        return cd_command(name);
    };
    let separator = if dir.contains('\\') && !dir.contains('/') {
        '\\'
    } else {
        '/'
    };
    let joined = format!("{}{separator}{name}", dir.trim_end_matches(['/', '\\']));
    // `~` only expands unquoted.
    match joined.strip_prefix("~/") {
        Some(rest) => quoted(rest).map(|rest| format!("cd ~/{rest}")),
        None => cd_command(&joined),
    }
}

/// `cd` into `name`, quoted so bash, PowerShell and cmd all accept it.
/// `None` when no quoting is safe in all three: a downloaded folder's name
/// must never run as a command.
pub(super) fn cd_command(name: &str) -> Option<String> {
    quoted(name).map(|name| format!("cd {name}"))
}

fn quoted(name: &str) -> Option<String> {
    // PowerShell also ends a double-quoted string at a curly double quote.
    if !name.contains(['$', '`', '"', '\u{201c}', '\u{201d}', '\u{201e}']) {
        return Some(format!("\"{name}\""));
    }
    // No expansion inside single quotes (bash and PowerShell). To cmd they
    // are ordinary letters, so `&` would start a second command, and
    // PowerShell also ends the string at a curly single quote.
    let unsafe_in_single = [
        '&', '|', '<', '>', '^', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}',
    ];
    (!name.contains(unsafe_in_single)).then(|| format!("'{}'", name.replace('\'', "''")))
}

impl ButtonsApp {
    /// The navigation rows of the left panel. Draws nothing unless enabled.
    pub(super) fn dock_navigation(&mut self, ui: &mut egui::Ui) {
        let options = self.preferences.dock_navigation.clone();
        if !options.buttons && !options.folders {
            return;
        }
        let mut run = None;
        if options.buttons {
            let entries = [
                (
                    crate::i18n::key("↑ Up"),
                    "cd ..",
                    crate::i18n::key("cd ..  (the parent folder)"),
                ),
                (
                    crate::i18n::key("← Back"),
                    "cd -",
                    crate::i18n::key(
                        "cd -  (the folder you were in before; bash, zsh and PowerShell 7)",
                    ),
                ),
                (
                    crate::i18n::key("~ Home"),
                    "cd ~",
                    crate::i18n::key("cd ~  (your home folder)"),
                ),
                ("ls", "ls", crate::i18n::key("ls  (list this folder)")),
            ];
            let labels = entries.map(|(label, _, _)| {
                if label == "ls" {
                    label.to_owned()
                } else {
                    crate::i18n::literal(&self.locale, label)
                }
            });
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            dock_style::dock_button_rows(ui, &labels, 0.0, 0.0, |ui, index, size| {
                let (_, command, hint) = entries[index];
                if dock_style::dock_button(ui, size, labels[index])
                    .on_hover_text(crate::i18n::literal(&self.locale, hint))
                    .clicked()
                {
                    run = Some(command.to_owned());
                }
            });
        }
        if options.folders {
            let folders = self
                .tabs
                .get(self.focused)
                .filter(|tab| {
                    !tab.backend
                        .last_content()
                        .terminal_mode
                        .contains(egui_term::TerminalMode::ALT_SCREEN)
                })
                .map(|tab| {
                    let rows = tab.backend.screen_rows();
                    (listed_folders(&rows), listing_dir(&rows))
                })
                .unwrap_or((Vec::new(), ListingDir::Here));
            let (folders, dir) = folders;
            if folders.is_empty() {
                ui.spaced_label(
                    RichText::new(crate::i18n::literal(
                        &self.locale,
                        "Run ls or dir to get folder buttons",
                    ))
                    .small()
                    .color(self.colors().muted),
                );
            } else {
                // A folder without a safe command gets no button.
                let (labels, commands): (Vec<String>, Vec<String>) = folders
                    .iter()
                    .filter_map(|name| Some((format!("▸ {name}"), folder_cd_command(&dir, name)?)))
                    .unzip();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                dock_style::dock_button_rows(ui, &labels, 0.0, 0.0, |ui, index, size| {
                    if dock_style::dock_button(ui, size, labels[index])
                        .on_hover_text(&commands[index])
                        .clicked()
                    {
                        run = Some(commands[index].clone());
                    }
                });
            }
        }
        if let Some(command) = run {
            self.run_command(&command);
        }
        ui.add_space(8.0);
    }

    /// Settings → Experimental.
    pub(super) fn experimental_settings(&mut self, ui: &mut egui::Ui) {
        ui.spaced_heading(crate::i18n::literal(&self.locale, "Experimental"));
        ui.spaced_label(crate::i18n::literal(&self.locale, "Features still being tried out. Enable or disable them here; they may change or go away."));
        ui.add_space(6.0);
        if ui.spaced_checkbox(&mut self.preferences.text_backing.available, crate::i18n::literal(&self.locale, "Enable text backing controls"))
            .on_hover_text(crate::i18n::literal(&self.locale, "Allows soft backing behind terminal text. Off removes the backing and hides its status-bar controls; your adjustments are kept.")).changed() {
            self.persist_native_preferences();
        }
        self.text_backing_settings(ui);
        ui.separator();
        self.panel_background_settings(ui);
        ui.separator();
        ui.spaced_label(
            RichText::new(crate::i18n::literal(
                &self.locale,
                "Folder navigation in the left panel",
            ))
            .strong(),
        );
        let navigation = &mut self.preferences.dock_navigation;
        let mut changed = ui
            .spaced_checkbox(
                &mut navigation.buttons,
                crate::i18n::literal(&self.locale, "Up, Back, Home and ls buttons"),
            )
            .on_hover_text(crate::i18n::literal(
                &self.locale,
                "They type cd .., cd -, cd ~ and ls into the focused terminal.",
            ))
            .changed();
        changed |= ui
            .spaced_checkbox(
                &mut navigation.folders,
                crate::i18n::literal(&self.locale, "A button for each folder after ls or dir"),
            )
            .on_hover_text(crate::i18n::literal(&self.locale, "Reads the folders from the listing on screen (colored names, a trailing slash, or the d / <DIR> column), so it also works over SSH. Clicking one types cd \"name\". The buttons go away after the next cd."))
            .changed();
        changed |= ui
            .spaced_checkbox(
                &mut navigation.in_terminal,
                crate::i18n::literal(&self.locale, "Folder names in the listing become buttons inside the terminal"),
            )
            .on_hover_text(crate::i18n::literal(&self.locale, "Draws each folder name of the newest ls or dir as a button over its own text, in every pane. Click to cd into it; dragging over it still selects text. Full-screen programs never get buttons. The screen is only re-read when output changes."))
            .changed();
        ui.spaced_label(
            RichText::new(crate::i18n::literal(&self.locale, "Folder buttons depend on how your shell prints listings. A plain ls with colors off and no -F shows no folders."))
                .small()
                .color(self.colors().muted),
        );
        if changed {
            self.persist_native_preferences();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(lines: &[&str]) -> Vec<(String, Vec<bool>)> {
        lines
            .iter()
            .map(|line| ((*line).to_owned(), vec![false; line.chars().count()]))
            .collect()
    }

    #[test]
    fn folders_come_from_powershell_cmd_and_long_listings() {
        let rows = plain(&[
            "PS G:\\z\\app> dir",
            "Mode                 LastWriteTime         Length Name",
            "d-----        11/12/2026  10:03 AM                my docs",
            "-a----        11/12/2026  10:03 AM           1200 Cargo.toml",
            "d----          11/12/2026    10:03                src",
        ]);
        assert_eq!(listed_folders(&rows), ["my docs", "src"]);
        let rows = plain(&[
            "C:\\app>dir",
            "11/12/2026  10:03 AM    <DIR>          .",
            "11/12/2026  10:03 AM    <DIR>          ..",
            "11/12/2026  10:03 AM    <DIR>          target",
            "11/12/2026  10:03 AM             1,200 Cargo.toml",
        ]);
        assert_eq!(listed_folders(&rows), ["target"]);
        let rows = plain(&[
            "tom@box:~/app$ ls -la",
            "total 12",
            "drwxr-xr-x  5 tom tom 4096 Nov 12 10:03 .",
            "drwxr-xr-x  5 tom tom 4096 Nov 12 10:03 site packages",
            "-rw-r--r--  1 tom tom 1200 Nov 12 10:03 Cargo.toml",
            "tom@box:~/app$ ls -F",
            "docs/  src/  Cargo.toml  run.sh*",
        ]);
        assert_eq!(
            listed_folders(&rows),
            ["docs", "src"],
            "only the newest listing"
        );
    }

    #[test]
    fn colored_names_are_folders_and_a_later_cd_clears_them() {
        let text = "my docs  notes.txt  src";
        let mut colored = vec![false; text.len()];
        colored[..7].fill(true);
        colored[20..].fill(true);
        let mut rows = plain(&["$ ls"]);
        rows.push((text.to_owned(), colored));
        assert_eq!(listed_folders(&rows), ["my docs", "src"]);
        rows.extend(plain(&["$ cd src", "$ "]));
        assert!(listed_folders(&rows).is_empty(), "the listing is stale");
        assert!(listed_folders(&plain(&["$ echo hi", "docs/"])).is_empty());
        // The command scrolled away: long-listing rows still count, colors do not.
        let scrolled = plain(&["d----  11/12/2026  10:22 PM          src", "PS G:/app> "]);
        assert_eq!(listed_folders(&scrolled), ["src"]);
        let blue = vec![("docs  a.txt".to_owned(), vec![true; 11])];
        assert!(listed_folders(&blue).is_empty());
    }

    #[test]
    fn chained_and_prefixed_listings_count_and_other_output_does_not() {
        let rows = plain(&[
            "tom@box:~$ cd app && sudo \\ls -la",
            "drwxr-xr-x  5 tom tom 4096 Nov 12 10:03 src",
            "tom@box:~$ docker ps",
            "drwxr-xr-x  5 tom tom 4096 Nov 12 10:03 not-a-listing",
        ]);
        assert_eq!(listed_folders(&rows), ["src"], "ends at the next prompt");
        assert_eq!(listing_command("ls | wc -l"), None, "nothing listed");
        assert_eq!(listing_command("ls -la | less"), Some(ListingDir::Here));
        assert!(
            listed_folders(&plain(&["$ ls a b", "docs/"])).is_empty(),
            "two folders listed"
        );
        let rows = plain(&["$ ls && cd docs", "docs/", "$ "]);
        assert!(listed_folders(&rows).is_empty(), "a chained cd moves too");
    }

    #[test]
    fn long_listing_names_follow_the_time_in_any_style() {
        for row in [
            "drwxr-xr-x  2 tom tom 4096 Dec  2 01:05 my stuff",
            "drwxr-xr-x  2 tom tom 4096 Dec  2  2025 my stuff",
            "drwxr-xr-x  2 tom tom 4096 2026-12-02 01:05 my stuff",
            "drwxr-xr-x  2 tom tom 4096 2026-12-02 01:05:33.123456789 +0000 my stuff",
            "drwxr-xr-x@ - tom 30 Nov 17:31 my stuff",
            "drwxr-xr-x. 7 opc opc 4096 Dec  2 01:05 my stuff",
        ] {
            assert_eq!(
                long_listing_folder(row).as_deref(),
                Some("my stuff"),
                "{row}"
            );
        }
    }

    #[test]
    fn listing_another_folder_cds_through_it() {
        let rows = plain(&["$ ls -F /var/www", "html/  logs/"]);
        assert_eq!(listed_folders(&rows), ["html", "logs"]);
        let dir = listing_dir(&rows);
        assert_eq!(dir, ListingDir::Path("/var/www".into()));
        let cd = |dir: &ListingDir, name| folder_cd_command(dir, name).unwrap();
        assert_eq!(cd(&dir, "html"), "cd \"/var/www/html\"");
        assert_eq!(
            cd(&ListingDir::Path("~/src/".into()), "app"),
            "cd ~/\"src/app\""
        );
        assert_eq!(
            cd(&ListingDir::Path("C:\\code".into()), "app"),
            "cd \"C:\\code\\app\""
        );
        assert_eq!(cd(&ListingDir::Here, "app"), "cd \"app\"");
    }

    #[test]
    fn cd_is_quoted_for_every_shell() {
        let cd = |name| cd_command(name).unwrap();
        assert_eq!(cd("my docs"), "cd \"my docs\"");
        assert_eq!(cd("it's"), "cd \"it's\"");
        assert_eq!(cd("R&D"), "cd \"R&D\"");
        assert_eq!(cd("it\u{2019}s"), "cd \"it\u{2019}s\"");
        assert_eq!(cd("cost$5"), "cd 'cost$5'");
        assert_eq!(
            cd("\u{201c}new\u{201d}; calc"),
            "cd '\u{201c}new\u{201d}; calc'"
        );
    }

    #[test]
    fn a_folder_name_cannot_run_a_command() {
        for name in [
            "a$ & calc",                    // cmd: single quotes do not quote
            "a` | calc",                    // cmd
            "$x\u{2019}; calc; \u{2018}",   // PowerShell: curly quotes end it
            "\u{201d}; calc; $\u{2019}; x", // PowerShell
        ] {
            assert_eq!(cd_command(name), None, "{name}");
            let home = ListingDir::Path("~/src".into());
            assert_eq!(folder_cd_command(&home, name), None, "{name}");
        }
    }
}
