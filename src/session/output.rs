//! Bounded raw PTY output capture and activity metadata for CLI/AI consumers.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::marks::{CommandLog, CommandRecord, MarkScanner};
use super::secret_mask::{self, Mask};

pub(crate) const MAX_OUTPUT_CHARS: usize = 200_000;
const MAX_LAST_INPUT_CHARS: usize = 200_000;
/// Kept in front of the readable tail but never returned, so that a vault
/// secret cut in half by the end of the buffer is not readable either.
const TAIL_SLACK_CHARS: usize = 32_768;
/// The echo of a vault paste is hidden up to the end of its line, at most
/// this far (a full-screen program may never print a line end).
const MAX_HIDDEN_ECHO_CHARS: u64 = 4_096;

/// Output around the echo of a vault paste, in absolute positions.
struct HiddenEcho {
    start: u64,
    end: Option<u64>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct OutputSnapshot {
    pub stored_output_chars: usize,
    pub output_truncated: bool,
    pub last_input: String,
    pub last_input_at_ms: Option<u64>,
    pub last_output_at_ms: Option<u64>,
    pub last_updated_at_ms: u64,
    pub output_sequence: u64,
    pub input_sequence: u64,
}

struct State {
    tail: String,
    tail_chars: usize,
    output_truncated: bool,
    last_input: String,
    last_input_at_ms: Option<u64>,
    last_output_at_ms: Option<u64>,
    last_updated_at_ms: u64,
    output_sequence: u64,
    input_sequence: u64,
    /// Every output character ever recorded (the tail holds the last ones).
    total_chars: u64,
    marks: MarkScanner,
    commands: CommandLog,
    hidden: Vec<HiddenEcho>,
}

impl State {
    /// Characters of the tail that may be read.
    fn readable_chars(&self) -> usize {
        self.tail_chars.min(MAX_OUTPUT_CHARS)
    }

    /// Absolute position of the first kept character.
    fn tail_start(&self) -> u64 {
        self.total_chars - self.tail_chars as u64
    }

    /// The output between two absolute positions, without vault secrets.
    /// Everything that hands output to a reader goes through here.
    fn text(&self, start: u64, end: u64) -> String {
        let base = self.tail_start();
        let first_readable = self.total_chars - self.readable_chars() as u64;
        let start = start.clamp(first_readable, self.total_chars);
        let end = end.clamp(start, self.total_chars);
        let window = (start - base) as usize..(end - base) as usize;
        if window.is_empty() {
            return String::new();
        }
        let tail: Vec<char> = self.tail.chars().collect();
        let mut masks = secret_mask::find(&tail);
        masks.extend(self.hidden.iter().filter_map(|echo| {
            let end = echo.end.unwrap_or(self.total_chars);
            (end > base && end > echo.start).then(|| Mask {
                range: echo.start.saturating_sub(base) as usize..(end - base) as usize,
                label: secret_mask::HIDDEN_PASTE.to_owned(),
            })
        }));
        secret_mask::render(&tail, window, &secret_mask::merge(masks))
    }

    /// Ends open echoes at the first line end in `text`, which starts at the
    /// current position.
    fn close_hidden_echoes(&mut self, text: &str) {
        let position = self.total_chars;
        let tail_start = self.tail_start();
        self.hidden
            .retain(|echo| echo.end.is_none_or(|end| end > tail_start));
        if self.hidden.iter().all(|echo| echo.end.is_some()) {
            return;
        }
        let added = text.chars().count() as u64;
        let line_end = text
            .chars()
            .position(|c| c == '\n')
            .map(|index| position + index as u64);
        for echo in self.hidden.iter_mut().filter(|echo| echo.end.is_none()) {
            let limit = echo.start + MAX_HIDDEN_ECHO_CHARS;
            echo.end = match line_end {
                Some(end) => Some(end.min(limit)),
                None => (position + added >= limit).then_some(limit),
            };
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            tail: String::new(),
            tail_chars: 0,
            output_truncated: false,
            last_input: String::new(),
            last_input_at_ms: None,
            last_output_at_ms: None,
            last_updated_at_ms: now_ms(),
            output_sequence: 0,
            input_sequence: 0,
            total_chars: 0,
            marks: MarkScanner::default(),
            commands: CommandLog::default(),
            hidden: Vec::new(),
        }
    }
}

pub(crate) struct OutputCapture {
    state: Mutex<State>,
    activity_at_ms: AtomicU64,
}

impl Default for OutputCapture {
    fn default() -> Self {
        let state = State::default();
        Self {
            activity_at_ms: AtomicU64::new(state.last_updated_at_ms),
            state: Mutex::new(state),
        }
    }
}

impl std::fmt::Debug for OutputCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("OutputCapture")
            .field(&self.snapshot())
            .finish()
    }
}

impl PartialEq for OutputCapture {
    fn eq(&self, other: &Self) -> bool {
        self.snapshot() == other.snapshot()
    }
}

impl Eq for OutputCapture {}

impl OutputCapture {
    /// Called from Alacritty's existing PTY reader; retain its chunk-wise UTF-8 behavior.
    pub(crate) fn record_output_bytes(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(bytes);
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let added_chars = text.chars().count();
        let now = now_ms();
        let found = state.marks.scan(bytes);
        if !found.is_empty() {
            let base = state.total_chars;
            let (mut counted_to, mut counted) = (0, 0u64);
            for mark in found {
                counted += String::from_utf8_lossy(&bytes[counted_to..mark.end])
                    .chars()
                    .count() as u64;
                counted_to = mark.end;
                state.commands.apply(mark.mark, base + counted, now);
            }
        }
        state.close_hidden_echoes(&text);
        state.total_chars = state.total_chars.saturating_add(added_chars as u64);
        state.tail.push_str(&text);
        state.tail_chars = state.tail_chars.saturating_add(added_chars);
        state.output_truncated |= state.tail_chars > MAX_OUTPUT_CHARS;
        const KEPT_CHARS: usize = MAX_OUTPUT_CHARS + TAIL_SLACK_CHARS;
        if state.tail_chars > KEPT_CHARS {
            let remove_chars = state.tail_chars - KEPT_CHARS;
            let remove_bytes = state
                .tail
                .char_indices()
                .nth(remove_chars)
                .map_or(state.tail.len(), |(index, _)| index);
            state.tail.drain(..remove_bytes);
            state.tail_chars = KEPT_CHARS;
        }
        state.last_output_at_ms = Some(now);
        state.last_updated_at_ms = now;
        self.activity_at_ms.store(now, Ordering::Relaxed);
        state.output_sequence = state.output_sequence.saturating_add(1);
    }

    /// Shell integration marks seen so far (see `session::marks`).
    pub(crate) fn commands(&self) -> CommandLog {
        self.state
            .lock()
            .map(|state| state.commands.clone())
            .unwrap_or_default()
    }

    /// When the terminal last got input and last printed, in milliseconds
    /// since 1970.
    pub(crate) fn activity(&self) -> (Option<u64>, Option<u64>) {
        self.state
            .lock()
            .map(|state| (state.last_input_at_ms, state.last_output_at_ms))
            .unwrap_or_default()
    }

    /// Counts output chunks; changes whenever new output arrives.
    pub(crate) fn output_sequence(&self) -> u64 {
        self.state
            .lock()
            .map(|state| state.output_sequence)
            .unwrap_or_default()
    }

    /// Every output character recorded so far: a position for `read_since`.
    pub(crate) fn position(&self) -> u64 {
        self.state
            .lock()
            .map(|state| state.total_chars)
            .unwrap_or_default()
    }

    /// The raw output after `position`, at most the last `limit` characters.
    pub(crate) fn read_since(&self, position: u64, limit: usize) -> String {
        let Ok(state) = self.state.lock() else {
            return String::new();
        };
        let first = state.total_chars.saturating_sub(limit as u64);
        state.text(position.max(first), state.total_chars)
    }

    /// How many commands have finished; cheap to poll.
    pub(crate) fn finished_commands(&self) -> u64 {
        self.state
            .lock()
            .map(|state| state.commands.finished)
            .unwrap_or_default()
    }

    /// The raw output of `record` (up to `limit` trailing characters), while
    /// it is still in the tail. None once it scrolled out of the capture.
    pub(crate) fn command_output(&self, record: &CommandRecord, limit: usize) -> Option<String> {
        let state = self.state.lock().ok()?;
        let tail_start = state.total_chars - state.readable_chars() as u64;
        let end = record.output_end.unwrap_or(state.total_chars);
        if record.output_start < tail_start || end < record.output_start {
            return None;
        }
        let start = record.output_start.max(end.saturating_sub(limit as u64));
        Some(state.text(start, end))
    }

    /// Called when the app sends bytes through the terminal's normal input path.
    pub(crate) fn record_input_bytes(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(bytes);
        let mut chars = text
            .chars()
            .rev()
            .take(MAX_LAST_INPUT_CHARS)
            .collect::<Vec<_>>();
        chars.reverse();
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let input: String = chars.into_iter().collect();
        state.last_input = secret_mask::mask_text(&input).into_owned();
        state.input_sequence = state.input_sequence.saturating_add(1);
        let now = now_ms();
        state.last_input_at_ms = Some(now);
        state.last_updated_at_ms = now;
        self.activity_at_ms.store(now, Ordering::Relaxed);
    }

    /// Update activity for a vault paste without retaining its literal bytes,
    /// and hide its echo from readers. Call before the bytes are written.
    pub(crate) fn record_sensitive_input(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.last_input.clear();
        let start = state.total_chars;
        state.hidden.push(HiddenEcho { start, end: None });
        state.input_sequence = state.input_sequence.saturating_add(1);
        let now = now_ms();
        state.last_input_at_ms = Some(now);
        state.last_updated_at_ms = now;
        self.activity_at_ms.store(now, Ordering::Relaxed);
    }

    /// Lock-free timestamp used by the renderer's idle-effect scheduler.
    pub(crate) fn last_updated_at_ms(&self) -> u64 {
        self.activity_at_ms.load(Ordering::Relaxed)
    }

    pub(crate) fn snapshot(&self) -> OutputSnapshot {
        let Ok(state) = self.state.lock() else {
            return OutputSnapshot::default();
        };
        OutputSnapshot {
            stored_output_chars: state.readable_chars(),
            output_truncated: state.output_truncated,
            last_input: state.last_input.clone(),
            last_input_at_ms: state.last_input_at_ms,
            last_output_at_ms: state.last_output_at_ms,
            last_updated_at_ms: state.last_updated_at_ms,
            output_sequence: state.output_sequence,
            input_sequence: state.input_sequence,
        }
    }

    pub(crate) fn read_chars(&self, limit: usize, from_top: bool) -> String {
        let Ok(state) = self.state.lock() else {
            return String::new();
        };
        let (total, limit) = (state.total_chars, limit as u64);
        if from_top {
            let start = total - state.readable_chars() as u64;
            state.text(start, start.saturating_add(limit))
        } else {
            state.text(total.saturating_sub(limit), total)
        }
    }

    pub(crate) fn read_lines(&self, limit: usize, from_top: bool) -> String {
        if limit == 0 {
            return String::new();
        }
        let Ok(state) = self.state.lock() else {
            return String::new();
        };
        let text = state.text(0, state.total_chars);
        let lines = text.lines().collect::<Vec<_>>();
        if from_top {
            lines.into_iter().take(limit).collect::<Vec<_>>().join("\n")
        } else {
            let start = lines.len().saturating_sub(limit);
            lines.into_iter().skip(start).collect::<Vec<_>>().join("\n")
        }
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::time::Instant;

    fn decode_hex(value: &str) -> Vec<u8> {
        value
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                let digit = |byte: u8| match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    b'A'..=b'F' => byte - b'A' + 10,
                    _ => panic!("invalid hex digit"),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect()
    }

    #[test]
    fn read_since_returns_only_later_output() {
        let capture = OutputCapture::default();
        capture.record_output_bytes("old ü ready\n".as_bytes());
        let position = capture.position();
        assert_eq!(capture.read_since(position, 100), "");
        capture.record_output_bytes(b"new line");
        assert_eq!(capture.read_since(position, 100), "new line");
        assert_eq!(capture.read_since(position, 4), "line");
        assert_eq!(capture.read_since(0, 100), "old ü ready\nnew line");
        capture.record_output_bytes("x".repeat(MAX_OUTPUT_CHARS).as_bytes());
        assert_eq!(
            capture.read_since(position, usize::MAX).len(),
            MAX_OUTPUT_CHARS
        );
    }

    #[test]
    fn activity_timestamp_tracks_input_and_output_without_a_snapshot_lock() {
        let capture = OutputCapture::default();
        let created_at = capture.last_updated_at_ms();
        capture.record_input_bytes(b"command");
        let after_input = capture.last_updated_at_ms();
        assert!(after_input >= created_at);
        assert_eq!(after_input, capture.snapshot().last_updated_at_ms);

        capture.record_output_bytes(b"result");
        let after_output = capture.last_updated_at_ms();
        assert!(after_output >= after_input);
        assert_eq!(after_output, capture.snapshot().last_updated_at_ms);
    }

    #[test]
    fn sensitive_input_updates_activity_without_keeping_prior_input_text() {
        let capture = OutputCapture::default();
        capture.record_input_bytes(b"previous ordinary command");
        capture.record_sensitive_input();
        let snapshot = capture.snapshot();
        assert!(snapshot.last_input.is_empty());
        assert!(snapshot.last_input_at_ms.is_some());
    }

    #[test]
    fn a_vault_paste_echo_is_hidden_up_to_the_end_of_its_line() {
        let capture = OutputCapture::default();
        capture.record_output_bytes(b"$ login ");
        capture.record_sensitive_input();
        // Not registered on purpose, and redrawn in pieces.
        capture.record_output_bytes(b"echo");
        capture.record_output_bytes(b"\recho-only-secret");
        assert_eq!(
            capture.read_chars(100, false),
            "$ login [vault paste hidden]"
        );
        capture.record_output_bytes(b" more\r\nwelcome\r\n");
        let text = "$ login [vault paste hidden]\nwelcome\r\n";
        assert_eq!(capture.read_chars(1_000, true), text);
        for limit in 0..60 {
            for from_top in [true, false] {
                assert!(!capture.read_chars(limit, from_top).contains("ec"));
            }
            assert!(!capture.read_since(limit as u64, 9).contains("ec"));
        }
        assert_eq!(capture.read_lines(1, true), "$ login [vault paste hidden]");
        // A program that never ends the line does not hide output forever.
        capture.record_sensitive_input();
        capture.record_output_bytes(&[b'x'; 5_000]);
        capture.record_output_bytes(b"later");
        assert!(capture.read_chars(20, false).ends_with("xlater"));
    }

    #[test]
    fn registered_secrets_stay_hidden_at_every_edge_of_the_buffer() {
        assert!(secret_mask::register("buffer-edge-4711", "SECRET_EDGE"));
        let capture = OutputCapture::default();
        capture.record_output_bytes(b"cat .env\r\nKEY=buffer-edge-4711\r\n");
        assert_eq!(capture.read_lines(1, false), "KEY=[SECRET_EDGE]");
        for limit in 1..30 {
            let text = capture.read_chars(limit, false);
            assert!(!text.contains("47") && !text.contains("11"), "{text}");
        }
        // Push it over the start of the readable tail one character at a time.
        capture.record_output_bytes("y".repeat(MAX_OUTPUT_CHARS - 24).as_bytes());
        for _ in 0..40 {
            capture.record_output_bytes(b"z");
            let text = capture.read_chars(40, true);
            assert!(!text.contains("47") && !text.contains("11"), "{text}");
        }
    }

    #[test]
    fn output_transcript_fixture_preserves_raw_controls_and_chunkwise_utf8() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/output-transcript.json"))
                .unwrap();
        assert_eq!(fixture["sourceRevision"], "032c9f2");

        for case in fixture["cases"].as_array().unwrap() {
            let capture = OutputCapture::default();
            let chunks = case["chunksHex"].as_array().unwrap();
            for chunk in chunks {
                capture.record_output_bytes(&decode_hex(chunk.as_str().unwrap()));
            }
            let expected = case["expected"].as_str().unwrap();
            assert_eq!(
                capture.read_chars(MAX_OUTPUT_CHARS, true),
                expected,
                "{}",
                case["name"]
            );
            assert_eq!(capture.snapshot().output_sequence, chunks.len() as u64);
            assert!(!capture.snapshot().output_truncated);
        }
    }

    #[test]
    fn identical_redraw_chunks_are_activity_even_when_text_repeats() {
        let capture = OutputCapture::default();
        capture.record_output_bytes(b"building 20%\r");
        capture.record_output_bytes(b"building 20%\r");

        assert_eq!(
            capture.read_chars(MAX_OUTPUT_CHARS, true),
            "building 20%\rbuilding 20%\r"
        );
        assert_eq!(capture.snapshot().output_sequence, 2);
        assert!(capture.snapshot().last_output_at_ms.is_some());
    }

    #[test]
    fn output_tail_clamps_by_unicode_scalar_without_partial_utf8() {
        let capture = OutputCapture::default();
        let output = "🧪".repeat(MAX_OUTPUT_CHARS + 1);
        capture.record_output_bytes(output.as_bytes());

        assert_eq!(capture.snapshot().stored_output_chars, MAX_OUTPUT_CHARS);
        assert!(capture.snapshot().output_truncated);
        assert_eq!(capture.read_chars(2, false), "🧪🧪");
        assert_eq!(capture.read_chars(2, true), "🧪🧪");
    }

    #[test]
    fn shell_marks_record_exit_codes_and_command_output() {
        let capture = OutputCapture::default();
        capture.record_output_bytes(b"\x1b]133;A\x07$ \x1b]133;B\x07");
        assert!(capture.commands().active);
        capture.record_output_bytes(b"ls\r\n\x1b]133;C\x07a.txt\r\n");
        capture.record_output_bytes(b"b.txt\r\n\x1b]133;D;2\x07\x1b]133;A\x07$ ");
        let log = capture.commands();
        let done = log.last_finished().unwrap();
        assert_eq!(done.exit_code, Some(2));
        assert_eq!(capture.finished_commands(), 1);
        let output = capture.command_output(done, 1_000).unwrap();
        assert!(
            output.starts_with("a.txt") && output.contains("b.txt"),
            "{output:?}"
        );
        assert!(!output.contains("$ "), "prompt is not output: {output:?}");
        assert_eq!(capture.command_output(done, 6).unwrap().chars().count(), 6);
    }

    #[test]
    #[ignore = "manual output observer throughput and lock/allocation probe"]
    fn manual_output_capture_throughput_probe() {
        const TRIALS: usize = 5;
        const TOTAL_BYTES: usize = 32 * 1024 * 1024;
        const CHUNK_BYTES: usize = 4 * 1024;
        let chunk = vec![b'x'; CHUNK_BYTES];
        for trial in 1..=TRIALS {
            let capture = OutputCapture::default();
            let mut durations = Vec::with_capacity(TOTAL_BYTES / CHUNK_BYTES);
            let started = Instant::now();
            for _ in 0..(TOTAL_BYTES / CHUNK_BYTES) {
                let chunk_started = Instant::now();
                capture.record_output_bytes(&chunk);
                durations.push(chunk_started.elapsed());
            }
            let elapsed = started.elapsed();
            durations.sort_unstable();
            let p95 = durations[durations.len() * 95 / 100];
            let max = durations.last().copied().unwrap_or_default();
            let tail_read_started = Instant::now();
            let tail = capture.read_chars(MAX_OUTPUT_CHARS, false);
            let tail_read_elapsed = tail_read_started.elapsed();
            let snapshot = capture.snapshot();
            let mib_per_second = TOTAL_BYTES as f64 / (1024.0 * 1024.0) / elapsed.as_secs_f64();

            assert_eq!(snapshot.stored_output_chars, MAX_OUTPUT_CHARS);
            assert_eq!(tail.chars().count(), MAX_OUTPUT_CHARS);
            println!(
                "trial={trial} bytes={TOTAL_BYTES} chunk_bytes={CHUNK_BYTES} elapsed_ms={} mib_per_second={mib_per_second:.2} record_chunk_p95_us={} record_chunk_max_us={} saturated_tail_read_us={}",
                elapsed.as_millis(),
                p95.as_micros(),
                max.as_micros(),
                tail_read_elapsed.as_micros(),
            );
        }
    }
}
