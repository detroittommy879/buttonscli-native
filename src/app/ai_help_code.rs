// What a code block in an AI Help answer offers: single commands, one script
// that only works whole, or plain code. Left panel buttons and the Paste
// buttons read the same result, so they never disagree about a command.
use crate::settings::{CommandPreset, PresetKind};

/// Longest label a button gets from a command or an AI label.
const LABEL_CHARS: usize = 28;
/// At most this many entries from one code block.
const BLOCK_LIMIT: usize = 40;

/// One part of a code block, in order. `source` is the block's own text.
#[derive(Debug, PartialEq)]
pub(super) enum BlockPart {
    /// Comments and sample output: shown, never offered as a command.
    Note(String),
    /// A button or separator for the left panel.
    Entry {
        source: String,
        entry: CommandPreset,
    },
}

#[derive(Debug, PartialEq)]
pub(super) enum CodeKind {
    /// Lines that each work by themselves.
    Commands(Vec<BlockPart>),
    /// Loops, functions, here-documents: only useful as a whole.
    Script,
    /// Another language, or text: copy only.
    Other,
}

impl CodeKind {
    /// Left panel entries (buttons and separators) in this block.
    pub(super) fn dock_entries(&self) -> Vec<CommandPreset> {
        let Self::Commands(parts) = self else {
            return Vec::new();
        };
        parts
            .iter()
            .filter_map(|part| match part {
                BlockPart::Entry { entry, .. } => Some(entry.clone()),
                BlockPart::Note(_) => None,
            })
            .collect()
    }

    pub(super) fn has_command(&self, command: &str) -> bool {
        matches!(self, Self::Commands(parts) if parts.iter().any(|part| {
            matches!(part, BlockPart::Entry { entry, .. } if entry.command == command)
        }))
    }
}

/// `text` cut to a button-sized label.
pub(super) fn short_label(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= LABEL_CHARS {
        return text.to_owned();
    }
    let cut: String = text.chars().take(LABEL_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Classify a fenced block by its language tag (may be empty) and text.
pub(super) fn code_kind(language: &str, code: &str) -> CodeKind {
    let shell = matches!(
        language.to_ascii_lowercase().as_str(),
        "" | "sh"
            | "bash"
            | "zsh"
            | "fish"
            | "shell"
            | "console"
            | "terminal"
            | "shell-session"
            | "shellsession"
            | "sh-session"
            | "powershell"
            | "pwsh"
            | "ps1"
            | "ps"
            | "cmd"
            | "bat"
            | "batch"
            | "dos"
    );
    // `Label :: command` lines are written for the app, whatever the tag says.
    if !shell && !code.contains(" :: ") {
        return CodeKind::Other;
    }
    if is_script(code) {
        return CodeKind::Script;
    }
    let parts = block_parts(code);
    if parts
        .iter()
        .any(|part| matches!(part, BlockPart::Entry { entry, .. } if entry.is_command()))
    {
        CodeKind::Commands(parts)
    } else {
        CodeKind::Other
    }
}

/// The command after a copied shell prompt (`$ ls`, `PS C:\> dir`).
fn after_prompt(line: &str) -> Option<&str> {
    let line = line.trim();
    line.strip_prefix("$ ")
        .or_else(|| {
            line.strip_prefix("PS ")
                .and_then(|rest| rest.split_once("> "))
                .map(|(_, command)| command)
        })
        .map(str::trim)
        .filter(|command| !command.is_empty())
}

/// `Label :: command` lines name their button, `--- Title` lines are
/// separators, a `# comment` names the command after it, and lines ending in
/// `\` continue on the next line. When some lines carry a shell prompt, the
/// lines without one are output. Buttons type without Enter: AI text is
/// reviewed in the terminal before it runs.
fn block_parts(code: &str) -> Vec<BlockPart> {
    let prompted = code.lines().any(|line| after_prompt(line).is_some());
    let mut parts = Vec::new();
    let mut entries = 0;
    let mut pending_label: Option<String> = None;
    let mut continued = String::new();
    let mut source = String::new();
    for raw in code.lines() {
        if !source.is_empty() {
            source.push('\n');
        }
        source.push_str(raw.trim_end());
        let first = continued.is_empty();
        let line = match after_prompt(raw) {
            Some(command) if first => command,
            None if prompted && first => {
                parts.push(BlockPart::Note(std::mem::take(&mut source)));
                continue;
            }
            _ => raw.trim(),
        };
        if let Some(head) = line.strip_suffix('\\') {
            continued.push_str(head.trim_end());
            continued.push(' ');
            continue;
        }
        let line = format!("{}{line}", std::mem::take(&mut continued));
        let line = line.trim();
        let source = std::mem::take(&mut source);
        if line.is_empty() || entries >= BLOCK_LIMIT {
            parts.push(BlockPart::Note(source));
            continue;
        }
        if let Some(title) = line.strip_prefix("---") {
            let title = title.trim().trim_matches('-').trim();
            entries += 1;
            parts.push(BlockPart::Entry {
                source,
                entry: CommandPreset {
                    kind: PresetKind::Separator,
                    label: short_label(title),
                    command: String::new(),
                    send_enter: false,
                    ..CommandPreset::default()
                },
            });
            pending_label = None;
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            let comment = comment.trim();
            if !comment.is_empty() && !comment.starts_with('!') {
                pending_label = Some(short_label(comment));
            }
            parts.push(BlockPart::Note(source));
            continue;
        }
        let (label, command) = match line.split_once(" :: ") {
            Some((label, command)) if !label.trim().is_empty() && !command.trim().is_empty() => {
                (short_label(label), command)
            }
            _ => (
                pending_label.take().unwrap_or_else(|| short_label(line)),
                line,
            ),
        };
        pending_label = None;
        entries += 1;
        parts.push(BlockPart::Entry {
            source,
            entry: CommandPreset::new(&label, &typeable(command), false),
        });
    }
    if !source.is_empty() {
        parts.push(BlockPart::Note(source));
    }
    parts
}

/// A command as it may be typed: a Tab would trigger completion, and other
/// control characters would act on the shell before anyone reviews the line.
fn typeable(command: &str) -> String {
    command
        .trim()
        .chars()
        .map(|ch| if ch == '\t' { ' ' } else { ch })
        .filter(|ch| !ch.is_control())
        .collect()
}

/// Whether the lines depend on each other, so pasting one alone is useless.
fn is_script(code: &str) -> bool {
    let lines: Vec<_> = code
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("---"))
        .collect();
    lines.len() > 1
        && lines.iter().any(|line| {
            let last_word = line.split_whitespace().last().unwrap_or_default();
            line.ends_with(['{', '(', '|', '['])
                || line.ends_with(" `")
                || line.ends_with("&&")
                || line.ends_with("||")
                || matches!(last_word, "do" | "then" | "else")
                || (line.starts_with("case ") && last_word == "in")
                || matches!(*line, "}" | ")" | "done" | "fi" | "esac" | "end" | "{")
                || (line.contains("<<") && !line.contains("<<<"))
                || leaves_quote_open(line)
        })
}

fn leaves_quote_open(line: &str) -> bool {
    let mut open = None;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match (open, ch) {
            // Windows paths end quotes with `\"`; only skip an escape that
            // has a character after it inside the same line.
            (None | Some('"'), '\\') if !line.contains(":\\") => {
                chars.next();
            }
            (None, '"' | '\'') => open = Some(ch),
            (Some(quote), ch) if ch == quote => open = None,
            // The rest is a comment (`ls  # don't`).
            (None, '#') => return false,
            _ => {}
        }
    }
    open.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(language: &str, code: &str) -> Vec<String> {
        code_kind(language, code)
            .dock_entries()
            .into_iter()
            .filter(CommandPreset::is_command)
            .map(|entry| entry.command)
            .collect()
    }

    #[test]
    fn code_blocks_become_left_panel_entries() {
        let entries = code_kind(
            "sh",
            "--- Disk\n# Check disk space\ndf -h\nFree memory :: free -m\n\njournalctl -u nginx \\\n  --since today\n#!/bin/bash\n",
        )
        .dock_entries();
        let shape: Vec<_> = entries
            .iter()
            .map(|entry| (entry.kind, entry.label.as_str(), entry.command.as_str()))
            .collect();
        assert_eq!(
            shape,
            [
                (PresetKind::Separator, "Disk", ""),
                (PresetKind::Command, "Check disk space", "df -h"),
                (PresetKind::Command, "Free memory", "free -m"),
                (
                    PresetKind::Command,
                    "journalctl -u nginx --since…",
                    "journalctl -u nginx --since today"
                ),
            ]
        );
        assert!(
            entries.iter().all(|entry| !entry.send_enter),
            "AI buttons only type"
        );
        assert_eq!(code_kind("", "\n\n"), CodeKind::Other);
        assert_eq!(code_kind("", &"ls\n".repeat(100)).dock_entries().len(), 40);
    }

    #[test]
    fn every_source_line_is_still_shown() {
        for code in [
            "# note\ndf -h\n\nfree -m",
            "$ ls\na  b\n$ pwd",
            "curl x \\\n  -o y\nls \\",
            &"ls\n".repeat(50),
        ] {
            let CodeKind::Commands(parts) = code_kind("sh", code) else {
                panic!("{code:?}");
            };
            let shown: Vec<_> = parts
                .into_iter()
                .map(|part| match part {
                    BlockPart::Note(source) | BlockPart::Entry { source, .. } => source,
                })
                .collect();
            assert_eq!(shown.join("\n"), code.trim_end_matches('\n'));
        }
    }

    #[test]
    fn prompts_are_removed_and_their_output_is_not_a_command() {
        assert_eq!(
            commands("console", "$ uname -r\n6.1.0\n$ df -h\n/dev/sda1 20G"),
            ["uname -r", "df -h"]
        );
        assert_eq!(
            commands("powershell", "PS C:\\Users\\me> Get-Process"),
            ["Get-Process"]
        );
        assert_eq!(commands("", "$env:PATH"), ["$env:PATH"]);
    }

    #[test]
    fn scripts_and_other_languages_are_not_split_into_lines() {
        for script in [
            "for f in *.log; do\n  gzip \"$f\"\ndone",
            "cat > a.txt <<EOF\nhello\nEOF",
            "Get-ChildItem |\n  Sort-Object Length",
            "if ($x) {\n  Remove-Item $x\n}",
            "git commit -m \"first\nsecond\"",
        ] {
            assert_eq!(code_kind("", script), CodeKind::Script, "{script}");
        }
        assert_eq!(code_kind("python", "print(1)"), CodeKind::Other);
        assert_eq!(code_kind("text", "total 4"), CodeKind::Other);
        assert_eq!(commands("text", "Disk :: df -h"), ["df -h"]);
    }

    #[test]
    fn ordinary_command_lists_stay_separate() {
        for code in [
            "for f in *; do echo $f; done\nls",
            "ls  # don't worry\npwd",
            "echo `date`\npwd",
            "echo \"it's fine\"\npwd",
            "cd \"C:\\Program Files\\\"\ndir",
            "echo it\\'s\npwd",
        ] {
            assert_eq!(commands("", code).len(), 2, "{code}");
        }
    }

    #[test]
    fn typed_commands_carry_no_control_characters() {
        assert_eq!(commands("", "ls\t-la\u{1b}[31m\u{3}"), ["ls -la[31m"]);
    }
}
