//! Keeps vault secrets out of text that leaves the app (control API, MCP,
//! AI Help, Agent Mode): every place a known secret appears is replaced by
//! its handle, `[SECRET_…]`.
//!
//! Only fingerprints are kept (a keyed rolling hash of the first characters
//! and a salted SHA-256 of the whole), so locking the vault still removes the
//! secrets themselves from memory while old terminal output stays masked.
//!
//! This stops accidents (an echo, a log line, a config dump). It cannot stop
//! a program that prints a secret in another form (base64, reversed, split).

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{OnceLock, RwLock};

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Shorter secrets would mask ordinary words, and seeing what gets masked
/// would give them away. Agents may not paste them.
pub(crate) const MIN_MASKED_CHARS: usize = 8;
/// What stands in for the echo of a vault paste.
pub(crate) const HIDDEN_PASTE: &str = "vault paste hidden";
/// 2^61 - 1.
const PRIME: u64 = (1 << 61) - 1;

struct Fingerprint {
    chars: usize,
    digest: [u8; 32],
    handle: String,
}

struct Registry {
    base: u64,
    salt: [u8; 16],
    /// By the rolling hash of the first `MIN_MASKED_CHARS` characters.
    prints: HashMap<u64, Vec<Fingerprint>>,
}

/// None if the system has no random source: then nothing can be registered,
/// and `register` says so.
fn registry() -> Option<&'static RwLock<Registry>> {
    static REGISTRY: OnceLock<Option<RwLock<Registry>>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            let (mut base, mut salt) = ([0_u8; 8], [0_u8; 16]);
            getrandom::fill(&mut base).ok()?;
            getrandom::fill(&mut salt).ok()?;
            Some(RwLock::new(Registry {
                base: u64::from_le_bytes(base) % (PRIME - 1_000) + 500,
                salt,
                prints: HashMap::new(),
            }))
        })
        .as_ref()
}

fn mul(left: u64, right: u64) -> u64 {
    (u128::from(left) * u128::from(right) % u128::from(PRIME)) as u64
}

impl Registry {
    fn prefix_hash(&self, chars: impl Iterator<Item = char>) -> u64 {
        chars.fold(0, |hash, c| (mul(hash, self.base) + u64::from(c)) % PRIME)
    }

    fn digest(&self, chars: impl Iterator<Item = char>) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.salt);
        let mut buffer = Zeroizing::new([0_u8; 4]);
        for c in chars {
            hasher.update(c.encode_utf8(&mut *buffer).as_bytes());
        }
        hasher.finalize().into()
    }

    /// Where registered secrets stand in `seen`, as ranges of its indices.
    fn find(&self, seen: &[(char, usize)], found: &mut Vec<Mask>) {
        if seen.len() < MIN_MASKED_CHARS {
            return;
        }
        let char_at = |index: usize| seen[index].0;
        let top = (1..MIN_MASKED_CHARS).fold(1, |power, _| mul(power, self.base));
        let mut hash = self.prefix_hash((0..MIN_MASKED_CHARS).map(char_at));
        for start in 0..=seen.len() - MIN_MASKED_CHARS {
            if start > 0 {
                let gone = mul(u64::from(char_at(start - 1)), top);
                let next = u64::from(char_at(start + MIN_MASKED_CHARS - 1));
                hash = (mul((hash + PRIME - gone) % PRIME, self.base) + next) % PRIME;
            }
            let Some(prints) = self.prints.get(&hash) else {
                continue;
            };
            let longest = prints
                .iter()
                .filter(|print| {
                    start + print.chars <= seen.len()
                        && self.digest((start..start + print.chars).map(char_at)) == print.digest
                })
                .max_by_key(|print| print.chars);
            if let Some(print) = longest {
                found.push(Mask {
                    range: seen[start].1..seen[start + print.chars - 1].1 + 1,
                    label: print.handle.clone(),
                });
            }
        }
    }
}

/// Characters (by index) to replace with `[label]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mask {
    pub range: Range<usize>,
    pub label: String,
}

fn counts(c: char) -> bool {
    !c.is_whitespace() && !c.is_control()
}

/// Remembers how to recognize `secret` until the app closes. False when it is
/// too short to hide.
pub(crate) fn register(secret: &str, handle: &str) -> bool {
    let chars = secret.chars().filter(|c| counts(*c)).count();
    if chars < MIN_MASKED_CHARS {
        return false;
    }
    let Some(mut registry) = registry().and_then(|registry| registry.write().ok()) else {
        return false;
    };
    let kept = || secret.chars().filter(|c| counts(*c));
    let prefix = registry.prefix_hash(kept().take(MIN_MASKED_CHARS));
    let digest = registry.digest(kept());
    let prints = registry.prints.entry(prefix).or_default();
    if !prints.iter().any(|print| print.digest == digest) {
        prints.push(Fingerprint {
            chars,
            digest,
            handle: handle.to_owned(),
        });
    }
    true
}

/// Every registered secret in raw terminal text, sorted and not overlapping.
/// Color codes, cursor moves, line wraps and spaces inside a secret do not
/// hide it: shells add those when they draw a command line.
pub(crate) fn find(text: &[char]) -> Vec<Mask> {
    let Some(registry) = registry().and_then(|registry| registry.read().ok()) else {
        return Vec::new();
    };
    if registry.prints.is_empty() {
        return Vec::new();
    }
    let (seen, strings) = visible(text);
    let mut found = Vec::new();
    registry.find(&seen, &mut found);
    // Titles and shell integration marks carry whole command lines.
    for string in strings {
        let body: Vec<_> = plain(text, string.clone()).collect();
        registry.find(&body, &mut found);
        if text[string.clone()].contains(&'\\') {
            let unescaped: Vec<(char, usize)> =
                super::marks::unescape_633(&text[string.clone()].iter().collect::<String>())
                    .chars()
                    .filter(|c| counts(*c))
                    .map(|c| (c, 0))
                    .collect();
            let mut inside = Vec::new();
            registry.find(&unescaped, &mut inside);
            found.extend(inside.into_iter().take(1).map(|mask| Mask {
                range: string.clone(),
                label: mask.label,
            }));
        }
    }
    merge(found)
}

pub(crate) fn merge(mut masks: Vec<Mask>) -> Vec<Mask> {
    masks.sort_by_key(|mask| (mask.range.start, std::cmp::Reverse(mask.range.end)));
    let mut merged: Vec<Mask> = Vec::with_capacity(masks.len());
    for mask in masks {
        match merged.last_mut() {
            Some(last) if mask.range.start < last.range.end => {
                last.range.end = last.range.end.max(mask.range.end);
            }
            _ => merged.push(mask),
        }
    }
    merged
}

/// The characters in `window`, with each mask that touches it shown whole.
pub(crate) fn render(text: &[char], window: Range<usize>, masks: &[Mask]) -> String {
    let mut out = String::with_capacity(window.len());
    let mut position = window.start;
    for mask in masks {
        if mask.range.end <= position || mask.range.start >= window.end {
            continue;
        }
        if mask.range.start > position {
            out.extend(&text[position..mask.range.start]);
        }
        out.push('[');
        out.push_str(&mask.label);
        out.push(']');
        position = mask.range.end;
    }
    if position < window.end {
        out.extend(&text[position..window.end]);
    }
    out
}

/// Masks a short text: a title, a command line, a preset.
pub(crate) fn mask_text(text: &str) -> Cow<'_, str> {
    if text.len() < MIN_MASKED_CHARS {
        return Cow::Borrowed(text);
    }
    let empty = registry()
        .and_then(|registry| registry.read().ok())
        .is_none_or(|registry| registry.prints.is_empty());
    if empty {
        return Cow::Borrowed(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let masks = find(&chars);
    if masks.is_empty() {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(render(&chars, 0..chars.len(), &masks))
    }
}

fn plain(text: &[char], range: Range<usize>) -> impl Iterator<Item = (char, usize)> + '_ {
    range
        .map(|index| (text[index], index))
        .filter(|(c, _)| counts(*c))
}

/// The printed characters with their positions, and the bodies of control
/// strings (OSC, DCS…), which never contain an escape.
fn visible(text: &[char]) -> (Vec<(char, usize)>, Vec<Range<usize>>) {
    let mut seen = Vec::with_capacity(text.len());
    let mut strings = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let c = text[index];
        if c != '\u{1b}' {
            if counts(c) {
                seen.push((c, index));
            }
            index += 1;
            continue;
        }
        index += 1;
        match text.get(index) {
            Some('[') => {
                index += 1;
                while text.get(index).is_some_and(|c| (' '..='?').contains(c)) {
                    index += 1;
                }
                if text.get(index).is_some_and(|c| ('@'..='~').contains(c)) {
                    index += 1;
                }
            }
            Some(']' | 'P' | '_' | '^' | 'X') => {
                index += 1;
                let end = text[index..]
                    .iter()
                    .position(|c| matches!(c, '\u{7}' | '\u{1b}'))
                    .map(|length| index + length);
                // Without an end it is stray output: read on as text.
                if let Some(end) = end {
                    strings.push(index..end);
                    index = end;
                }
            }
            Some(_) => {
                while text.get(index).is_some_and(|c| (' '..='/').contains(c)) {
                    index += 1;
                }
                if text.get(index).is_some_and(|c| ('0'..='~').contains(c)) {
                    index += 1;
                }
            }
            None => {}
        }
    }
    (seen, strings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_masked_however_the_shell_draws_it() {
        assert!(register("mask-Test;value\\01", "SECRET_A"));
        for text in [
            "mask-Test;value\\01",
            "mask-\u{1b}[31mTest;\u{1b}[0mvalue\\01",
            "mask-Tes \rt;val\r\nue\\01",
            "mask-Test\u{1b}[12;1H;value\\01",
            "mask\u{1b}]0;title\u{7}-Test;value\\01",
            "mask\u{1b}(B-Test;value\\01",
        ] {
            assert_eq!(
                mask_text(&format!("a {text} b")),
                "a [SECRET_A] b",
                "{text:?}"
            );
        }
        assert_eq!(
            mask_text("x\u{1b}]0;run mask-Test;value\\01\u{7}y"),
            "x\u{1b}][SECRET_A]\u{7}y"
        );
        // VS Code's escaping in a command-line mark: any backslash hides it all.
        assert_eq!(
            mask_text("x\u{1b}]633;E;echo mask-Test\\x3bvalue\\\\01\u{7}y"),
            "x\u{1b}][SECRET_A]\u{7}y"
        );
        // An unfinished control string is ordinary text.
        assert_eq!(mask_text("\u{1b}]mask-Test;value\\01"), "\u{1b}][SECRET_A]");
        assert_eq!(mask_text("mask-Test;value\\0"), "mask-Test;value\\0");
    }

    #[test]
    fn overlapping_and_repeated_secrets_leave_nothing_behind() {
        assert!(register("overlap-one-", "SECRET_B"));
        assert!(register("overlap-one-longer", "SECRET_C"));
        assert!(register("longer-tail-9", "SECRET_D"));
        assert_eq!(mask_text("overlap-one-longer"), "[SECRET_C]");
        assert_eq!(mask_text("overlap-one-longer-tail-9."), "[SECRET_C].");
        assert_eq!(
            mask_text("overlap-one-overlap-one-"),
            "[SECRET_B][SECRET_B]"
        );
        assert!(!register("short 1", "SECRET_E"));
        assert_eq!(mask_text("short 1, a short 1"), "short 1, a short 1");
    }

    #[test]
    fn a_window_never_shows_part_of_a_secret() {
        assert!(register("window-secret-77", "SECRET_W"));
        let text: Vec<char> = "ab window-secret-77 yz".chars().collect();
        let masks = find(&text);
        for start in 0..=text.len() {
            for end in start..=text.len() {
                let shown = render(&text, start..end, &masks);
                for part in ["win", "sec", "ret", "-7", "77"] {
                    assert!(!shown.contains(part), "{start}..{end}: {shown}");
                }
            }
        }
    }
}
