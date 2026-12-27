pub mod settings;

use crate::types::Size;
use alacritty_terminal::event::{
    Event, EventListener, Notify, OnResize, WindowSize,
};
use alacritty_terminal::event_loop::{
    EventLoop, Msg, Notifier, SensitiveInput,
};
use alacritty_terminal::grid::{Dimensions, Indexed, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{
    Selection, SelectionRange, SelectionType as AlacrittySelectionType,
};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use alacritty_terminal::term::{
    self,
    cell::{Cell, Flags},
    test::TermSize,
    viewport_to_point, Term, TermMode,
};
use alacritty_terminal::vte::ansi::{
    Color, CursorStyle, Handler, NamedPrivateMode, PrivateMode,
};
use alacritty_terminal::{tty, Grid};
use egui::Modifiers;
use settings::BackendSettings;
use std::borrow::Cow;
use std::cmp::min;
use std::collections::HashSet;
use std::io::Result;
use std::ops::{Index, RangeInclusive};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{mpsc, Arc};

pub type TerminalMode = TermMode;

/// Shortest time between output-driven repaints, in milliseconds; 0 repaints
/// at once. The app raises it while its window is in the background or
/// minimized, so a busy program cannot keep the GPU drawing at full rate.
static OUTPUT_REPAINT_INTERVAL_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn set_output_repaint_interval(interval: std::time::Duration) {
    OUTPUT_REPAINT_INTERVAL_MS.store(
        interval.as_millis().min(u128::from(u64::MAX)) as u64,
        Ordering::Relaxed,
    );
}

fn request_output_repaint(context: &egui::Context) {
    match OUTPUT_REPAINT_INTERVAL_MS.load(Ordering::Relaxed) {
        // Still at once, but one frame: a plain `request_repaint` makes egui
        // draw two, for widgets that need a second pass to settle.
        0 => context.request_repaint_after(std::time::Duration::from_nanos(1)),
        // egui keeps the earliest deadline, so a flood of output still
        // draws at most once per interval.
        ms => {
            context.request_repaint_after(std::time::Duration::from_millis(ms))
        },
    }
}
pub type PtyEvent = Event;
pub type SelectionType = AlacrittySelectionType;
pub type ByteObserver = Arc<dyn Fn(&[u8]) + Send + Sync + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollbackState {
    pub history_lines: usize,
    pub viewport_lines: usize,
    /// Zero is the live bottom; `history_lines` is the oldest retained line.
    pub display_offset: usize,
    pub mouse_reporting: bool,
    pub alternate_screen: bool,
}

impl ScrollbackState {
    fn from_content(content: &RenderableContent) -> Self {
        Self {
            history_lines: content.history_size,
            viewport_lines: content.screen_lines,
            display_offset: content.display_offset,
            mouse_reporting: content
                .terminal_mode
                .intersects(TermMode::MOUSE_MODE),
            alternate_screen: content
                .terminal_mode
                .contains(TermMode::ALT_SCREEN),
        }
    }

    pub fn available(self) -> bool {
        self.history_lines > 0
            && !self.alternate_screen
            && !self.mouse_reporting
    }
}

#[derive(Debug, Clone)]
pub enum BackendCommand {
    Write(Vec<u8>),
    WriteSensitive(SensitiveInput),
    Scroll(i32),
    Resize(Size, Size),
    SelectStart(SelectionType, f32, f32),
    SelectUpdate(f32, f32),
    ProcessLink(LinkAction, Point),
    MouseReport(MouseButton, Modifiers, Point, bool),
}

#[derive(Debug, Clone)]
pub enum MouseMode {
    Sgr,
    Normal(bool),
}

impl From<TermMode> for MouseMode {
    fn from(term_mode: TermMode) -> Self {
        if term_mode.contains(TermMode::SGR_MOUSE) {
            MouseMode::Sgr
        } else if term_mode.contains(TermMode::UTF8_MOUSE) {
            MouseMode::Normal(true)
        } else {
            MouseMode::Normal(false)
        }
    }
}

#[derive(Debug, Clone)]
pub enum MouseButton {
    LeftButton = 0,
    MiddleButton = 1,
    RightButton = 2,
    LeftMove = 32,
    MiddleMove = 33,
    RightMove = 34,
    NoneMove = 35,
    ScrollUp = 64,
    ScrollDown = 65,
    Other = 99,
}

#[derive(Debug, Clone)]
pub enum LinkAction {
    Clear,
    Hover,
    Open,
}

#[derive(Clone, Copy, Debug)]
pub struct TerminalSize {
    pub cell_width: u16,
    pub cell_height: u16,
    num_cols: u16,
    num_lines: u16,
    layout_size: Size,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            cell_width: 1,
            cell_height: 1,
            num_cols: 80,
            num_lines: 50,
            layout_size: Size::default(),
        }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        self.num_lines as usize
    }

    fn columns(&self) -> usize {
        self.num_cols as usize
    }

    fn last_column(&self) -> Column {
        Column(self.num_cols as usize - 1)
    }

    fn bottommost_line(&self) -> Line {
        Line(self.num_lines as i32 - 1)
    }
}

impl From<TerminalSize> for WindowSize {
    fn from(size: TerminalSize) -> Self {
        Self {
            num_lines: size.num_lines,
            num_cols: size.num_cols,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        }
    }
}

pub struct TerminalBackend {
    pub id: u64,
    pub url_regex: RegexSearch,
    term: Arc<FairMutex<Term<EventProxy>>>,
    size: TerminalSize,
    notifier: Option<Notifier>,
    virtual_parser: Option<alacritty_terminal::vte::ansi::Processor>,
    #[cfg(windows)]
    child_process_id: Option<std::num::NonZeroU32>,
    last_content: RenderableContent,
    input_observer: Option<ByteObserver>,
    content_dirty: Arc<AtomicBool>,
    scroll_to_bottom_pending: bool,
    search_dirty: Arc<AtomicBool>,
    search_query: Option<String>,
    search_matches: Vec<Match>,
    current_search_match: Option<usize>,
    /// The last SGR click report, e.g. `0;67;23`, and when it was sent. If the
    /// shell prints it back, mouse reporting is stale (see `sync`).
    mouse_echo: Option<(String, std::time::Instant)>,
    stale_mouse_mode_cleared: bool,
}

impl TerminalBackend {
    pub fn new(
        id: u64,
        app_context: egui::Context,
        pty_event_proxy_sender: Sender<(u64, PtyEvent)>,
        settings: BackendSettings,
    ) -> Result<Self> {
        Self::new_with_observers(
            id,
            app_context,
            pty_event_proxy_sender,
            settings,
            None,
            None,
        )
    }

    /// Attach lightweight callbacks to input writes and the existing PTY read loop.
    pub fn new_with_observers(
        id: u64,
        app_context: egui::Context,
        pty_event_proxy_sender: Sender<(u64, PtyEvent)>,
        settings: BackendSettings,
        input_observer: Option<ByteObserver>,
        output_observer: Option<ByteObserver>,
    ) -> Result<Self> {
        let pty_config = tty::Options {
            shell: Some(tty::Shell::new(settings.shell, settings.args)),
            working_directory: settings.working_directory,
            // Advertise this emulator's capabilities, not those of its launcher.
            // Inheriting TERM=dumb makes SSH/ncurses omit color and cursor motion.
            env: {
                let mut env = settings.env;
                env.insert("TERM".into(), "xterm-256color".into());
                env.insert("COLORTERM".into(), "truecolor".into());
                env
            },
            ..tty::Options::default()
        };
        // Surface clipboard queries so the adapter can explicitly reply empty.
        // The UI never supplies OS clipboard contents to these requests.
        let config = term::Config {
            osc52: term::Osc52::CopyPaste,
            ..term::Config::default()
        };
        let terminal_size = TerminalSize::default();
        let pty = tty::new(&pty_config, terminal_size.into(), id)?;
        #[cfg(windows)]
        let child_process_id = pty.child_watcher().pid();
        let search_dirty = Arc::new(AtomicBool::new(true));
        let output_observer = {
            let search_dirty = Arc::clone(&search_dirty);
            let output_observer = output_observer.clone();
            Some(Arc::new(move |bytes: &[u8]| {
                search_dirty.store(true, Ordering::Relaxed);
                if let Some(observer) = &output_observer {
                    observer(bytes);
                }
            }) as ByteObserver)
        };
        let (event_sender, event_receiver) = mpsc::channel();
        let content_dirty = Arc::new(AtomicBool::new(true));
        let event_proxy = EventProxy(event_sender, content_dirty.clone());
        let mut term = Term::new(config, &terminal_size, event_proxy.clone());
        let mut initial_content = RenderableContent {
            terminal_mode: *term.mode(),
            terminal_size,
            cursor: term.grid_mut().cursor_cell().clone(),
            ..Default::default()
        };
        initial_content.snapshot_viewport(term.grid());
        let term = Arc::new(FairMutex::new(term));
        let pty_event_loop = EventLoop::new_with_output_observer(
            term.clone(),
            event_proxy,
            pty,
            false,
            false,
            output_observer,
        )?;
        let notifier = Notifier(pty_event_loop.channel());
        let url_regex = RegexSearch::new(r#"(ipfs:|ipns:|magnet:|mailto:|gemini://|gopher://|https://|http://|news:|file://|git://|ssh:|ftp://)[^\u{0000}-\u{001F}\u{007F}-\u{009F}<>"\s{-}\^⟨⟩`]+"#).unwrap();
        let _pty_event_loop_thread = pty_event_loop.spawn();
        let _pty_event_subscription = std::thread::Builder::new()
            .name(format!("pty_event_subscription_{}", id))
            .spawn(move || {
                while let Ok(event) = event_receiver.recv() {
                    // Wakeups need a repaint, not a second unbounded UI queue.
                    if matches!(
                        event,
                        Event::Wakeup
                            | Event::MouseCursorDirty
                            | Event::CursorBlinkingChange
                    ) {
                        request_output_repaint(&app_context);
                        continue;
                    }
                    if pty_event_proxy_sender.send((id, event.clone())).is_err()
                    {
                        break;
                    }
                    app_context.request_repaint();
                    if matches!(event, Event::Exit) {
                        break;
                    }
                }
            })?;

        Ok(Self {
            id,
            url_regex,
            term: term.clone(),
            size: terminal_size,
            notifier: Some(notifier),
            virtual_parser: None,
            #[cfg(windows)]
            child_process_id,
            last_content: initial_content,
            input_observer,
            content_dirty,
            scroll_to_bottom_pending: false,
            search_dirty,
            search_query: None,
            search_matches: Vec::new(),
            current_search_match: None,
            mouse_echo: None,
            stale_mouse_mode_cleared: false,
        })
    }

    /// Use the real terminal grid/widget with application-owned I/O and no PTY.
    /// Protocol/clipboard events are discarded; only explicit user writes reach
    /// the input observer. No shell, event loop or child process is created.
    pub fn new_virtual(id: u64, input_observer: ByteObserver) -> Self {
        let size = TerminalSize::default();
        let content_dirty = Arc::new(AtomicBool::new(true));
        let (sender, _receiver) = mpsc::channel();
        let proxy = EventProxy(sender, content_dirty.clone());
        let mut terminal = Term::new(term::Config::default(), &size, proxy);
        let mut content = RenderableContent {
            terminal_mode: *terminal.mode(),
            terminal_size: size,
            cursor: terminal.grid_mut().cursor_cell().clone(),
            ..Default::default()
        };
        content.snapshot_viewport(terminal.grid());
        Self {
            id,
            url_regex: RegexSearch::new(r#"https?://[^\s<>\"\x00-\x1f]+"#)
                .unwrap(),
            term: Arc::new(FairMutex::new(terminal)),
            size,
            notifier: None,
            virtual_parser: Some(Default::default()),
            #[cfg(windows)]
            child_process_id: None,
            last_content: content,
            input_observer: Some(input_observer),
            content_dirty,
            scroll_to_bottom_pending: false,
            search_dirty: Arc::new(AtomicBool::new(true)),
            search_query: None,
            search_matches: Vec::new(),
            current_search_match: None,
            mouse_echo: None,
            stale_mouse_mode_cleared: false,
        }
    }

    /// Feed application-owned output through the same ANSI/grid parser as PTYs.
    pub fn feed_virtual_output(&mut self, bytes: &[u8]) {
        if let Some(parser) = &mut self.virtual_parser {
            parser.advance(&mut *self.term.lock(), bytes);
            self.content_dirty.store(true, Ordering::Release);
            self.search_dirty.store(true, Ordering::Release);
        }
    }

    pub fn is_virtual(&self) -> bool {
        self.virtual_parser.is_some()
    }

    pub fn columns(&self) -> usize {
        self.size.num_cols as usize
    }

    pub fn process_command(&mut self, cmd: BackendCommand) {
        // Queue keyboard input before taking the renderer/parser lock. A busy
        // output stream must not prevent interrupt or ordinary typing delivery.
        let cmd = match cmd {
            BackendCommand::Write(input) => {
                if let Some(observer) = &self.input_observer {
                    observer(&input);
                }
                self.write(input);
                self.scroll_to_bottom_pending = true;
                self.content_dirty.store(true, Ordering::Release);
                return;
            },
            BackendCommand::WriteSensitive(input) => {
                if let Some(notifier) = &self.notifier {
                    notifier.notify_sensitive(input);
                }
                self.scroll_to_bottom_pending = true;
                self.content_dirty.store(true, Ordering::Release);
                return;
            },
            BackendCommand::Resize(layout, font)
                if layout == self.size.layout_size
                    && font.width as u16 == self.size.cell_width
                    && font.height as u16 == self.size.cell_height =>
            {
                return
            },
            cmd => cmd,
        };
        if !matches!(
            &cmd,
            BackendCommand::ProcessLink(..) | BackendCommand::MouseReport(..)
        ) {
            self.content_dirty.store(true, Ordering::Release);
        }
        let term = self.term.clone();
        let mut term = term.lock();
        match cmd {
            BackendCommand::Write(_) | BackendCommand::WriteSensitive(_) => {
                unreachable!()
            },
            BackendCommand::Scroll(delta) => {
                self.scroll(&mut term, delta);
            },
            BackendCommand::Resize(layout_size, font_size) => {
                self.resize(&mut term, layout_size, font_size);
            },
            BackendCommand::SelectStart(selection_type, x, y) => {
                self.start_selection(&mut term, selection_type, x, y);
            },
            BackendCommand::SelectUpdate(x, y) => {
                self.update_selection(&mut term, x, y);
            },
            BackendCommand::ProcessLink(link_action, point) => {
                self.process_link_action(&term, link_action, point);
            },
            BackendCommand::MouseReport(button, modifiers, point, pressed) => {
                self.process_mouse_report(button, modifiers, point, pressed);
            },
        };
    }

    /// Paste clipboard text as the user's input. Control characters are
    /// stripped first (as par-term and kitty do), so clipboard content cannot
    /// smuggle escape sequences or end the bracketed-paste envelope.
    pub fn paste(&mut self, text: &str, bracketed_paste: bool) {
        let bracketed = bracketed_paste
            && self
                .last_content
                .terminal_mode
                .contains(TermMode::BRACKETED_PASTE);
        self.process_command(BackendCommand::Write(
            crate::view::paste_payload(text, bracketed),
        ));
    }

    /// Turn off mouse reporting locally. A program that enabled it and then
    /// exited or lost its connection leaves clicks typing `0;12;5M` into the
    /// shell; this ends that without touching the shell or other modes.
    pub fn reset_mouse_modes(&mut self) {
        let term = self.term.clone();
        let mut terminal = term.lock();
        disable_mouse_modes(&mut terminal);
        self.last_content.terminal_mode = *terminal.mode();
        self.mouse_echo = None;
        drop(terminal);
        self.content_dirty.store(true, Ordering::Release);
    }

    /// True once after `sync` turned off mouse reporting because the shell
    /// printed a click report back (the program that asked for it is gone).
    pub fn take_stale_mouse_notice(&mut self) -> bool {
        std::mem::take(&mut self.stale_mouse_mode_cleared)
    }

    /// Respond to terminal protocol requests without recording a user command,
    /// scrolling the viewport, or requiring this pane to own keyboard focus.
    pub fn reply_to_pty_event(
        &self,
        event: &PtyEvent,
        theme: Option<&crate::TerminalTheme>,
    ) {
        let reply = match event {
            Event::PtyWrite(text) => text.clone(),
            Event::TextAreaSizeRequest(formatter) => {
                formatter(self.size.into())
            },
            Event::ColorRequest(index, formatter) => {
                if *index >= alacritty_terminal::term::color::COUNT {
                    return;
                }
                let Some(theme) = theme else { return };
                let color = self.term.lock().colors()[*index]
                    .unwrap_or_else(|| theme.query_color(*index));
                formatter(color)
            },
            // Deny remote clipboard reads with an empty, correctly formatted
            // reply. Never disclose the OS clipboard or leave a TUI waiting.
            Event::ClipboardLoad(_, formatter) => formatter(""),
            _ => return,
        };
        self.write(reply.into_bytes());
    }

    pub(crate) fn report_window_focus(&self, focused: bool) {
        if self
            .last_content
            .terminal_mode
            .contains(TermMode::FOCUS_IN_OUT)
        {
            // TUI focus notifications are protocol traffic, not user input.
            self.write(if focused {
                &b"\x1b[I"[..]
            } else {
                &b"\x1b[O"[..]
            });
        }
    }

    pub fn selection_point(
        x: f32,
        y: f32,
        terminal_size: &TerminalSize,
        display_offset: usize,
    ) -> Point {
        let col = (x as usize) / (terminal_size.cell_width as usize);
        let col = min(Column(col), Column(terminal_size.num_cols as usize - 1));

        let line = (y as usize) / (terminal_size.cell_height as usize);
        let line = min(line, terminal_size.num_lines as usize - 1);

        viewport_to_point(display_offset, Point::new(line, col))
    }

    pub fn selectable_content(&self) -> String {
        // Alacritty preserves line breaks, wrapped lines and selections in history.
        self.term.lock().selection_to_string().unwrap_or_default()
    }

    /// Search this terminal's retained grid, including wrapped lines and scrollback.
    /// Results are cached until new PTY output arrives or another search is requested.
    pub fn search_next(
        &mut self,
        query: &str,
    ) -> std::result::Result<Option<(usize, usize)>, String> {
        self.search(query, true)
    }

    /// Move to the previous match in this terminal's retained grid.
    pub fn search_previous(
        &mut self,
        query: &str,
    ) -> std::result::Result<Option<(usize, usize)>, String> {
        self.search(query, false)
    }

    fn search(
        &mut self,
        query: &str,
        forward: bool,
    ) -> std::result::Result<Option<(usize, usize)>, String> {
        self.content_dirty.store(true, Ordering::Release);
        let query = query.trim();
        if query.is_empty() {
            self.clear_search();
            return Ok(None);
        }

        let query_changed = self.search_query.as_deref() != Some(query);
        let output_changed = self.search_dirty.swap(false, Ordering::Relaxed);
        if query_changed || output_changed {
            let term = self.term.clone();
            let terminal = term.lock();
            let matches = match collect_search_matches(&terminal, query) {
                Ok(matches) => matches,
                Err(error) => {
                    self.search_matches.clear();
                    self.current_search_match = None;
                    self.search_query = Some(query.to_owned());
                    self.last_content.search_highlights.clear();
                    self.last_content.current_search_highlights.clear();
                    return Err(error);
                },
            };
            self.search_matches = matches;
            self.current_search_match = None;
            self.search_query = Some(query.to_owned());
        }

        if self.search_matches.is_empty() {
            self.current_search_match = None;
            return Ok(None);
        }

        let count = self.search_matches.len();
        let index =
            next_search_index(self.current_search_match, count, forward);
        let term = self.term.clone();
        let mut terminal = term.lock();
        scroll_to_search_match(&mut terminal, &self.search_matches[index]);
        self.current_search_match = Some(index);
        Ok(Some((index + 1, count)))
    }

    pub fn clear_search(&mut self) {
        self.content_dirty.store(true, Ordering::Release);
        self.search_query = None;
        self.search_matches.clear();
        self.current_search_match = None;
        self.search_dirty.store(false, Ordering::Relaxed);
        self.last_content.search_highlights.clear();
        self.last_content.current_search_highlights.clear();
    }

    pub fn search_status(&self) -> (usize, Option<usize>) {
        (
            self.search_matches.len(),
            self.current_search_match.map(|index| index + 1),
        )
    }

    /// Select every retained line in this terminal, including scrollback.
    pub fn select_all(&mut self) {
        self.content_dirty.store(true, Ordering::Release);
        let term = self.term.clone();
        let mut terminal = term.lock();
        select_all_in_term(&mut terminal);
    }

    /// Drop the selection, if any.
    pub fn clear_selection(&mut self) {
        self.content_dirty.store(true, Ordering::Release);
        self.term.clone().lock().selection = None;
        self.last_content.selectable_range = None;
    }

    /// Clear the visible screen without sending input to or restarting the shell.
    /// The cleared viewport is retained in scrollback, matching normal `clear` behavior.
    pub fn clear_screen(&mut self) {
        let term = self.term.clone();
        let mut terminal = term.lock();
        clear_visible_screen(&mut terminal);
        drop(terminal);
        self.clear_search();
    }

    pub fn sync(&mut self) -> &RenderableContent {
        // Deep scrollback is expensive to clone. Idle paints and focus changes
        // can reuse the snapshot until output or a local grid mutation arrives.
        if !self.content_dirty.swap(false, Ordering::AcqRel) {
            return self.last_content();
        }
        let term = self.term.clone();
        let mut terminal = term.lock();
        if self.scroll_to_bottom_pending {
            terminal.scroll_display(Scroll::Bottom);
            self.scroll_to_bottom_pending = false;
        }
        if self.search_dirty.swap(false, Ordering::Relaxed) {
            if let Some(query) = self.search_query.as_deref() {
                let selected_match = self
                    .current_search_match
                    .and_then(|index| self.search_matches.get(index))
                    .cloned();
                self.search_matches = collect_search_matches(&terminal, query)
                    .unwrap_or_default();
                self.current_search_match = selected_match.and_then(|old| {
                    self.search_matches
                        .iter()
                        .position(|current| current == &old)
                });
            }
        }
        let selectable_range = match &terminal.selection {
            Some(s) => s.to_range(&terminal),
            None => None,
        };

        let cursor = terminal.grid_mut().cursor_cell().clone();
        // Copy only the visible cells. Cloning the whole grid copied every
        // retained scrollback row on each output frame while holding the
        // parser lock (about 27 ms at the default 10k lines, 200 columns).
        self.last_content.snapshot_viewport(terminal.grid());
        self.last_content.cursor_style = terminal.cursor_style();
        self.last_content.selectable_range = selectable_range;
        self.last_content.cursor = cursor.clone();
        self.last_content.terminal_mode = *terminal.mode();
        self.last_content.terminal_size = self.size;
        let (search_highlights, current_search_highlights) =
            visible_search_highlights(
                &terminal,
                &self.search_matches,
                self.current_search_match,
            );
        self.last_content.search_highlights = search_highlights;
        self.last_content.current_search_highlights = current_search_highlights;
        // A program that enabled mouse reporting and exited without turning
        // it off (or whose SSH link dropped) leaves the shell reading click
        // reports as typed text. If the shell echoes our last report, stop.
        if let Some((echo, sent)) = self.mouse_echo.take() {
            let mouse_mode = self
                .last_content
                .terminal_mode
                .intersects(TermMode::MOUSE_MODE);
            if mouse_mode && cursor_rows_contain(&terminal, &echo) {
                disable_mouse_modes(&mut terminal);
                self.last_content.terminal_mode = *terminal.mode();
                self.stale_mouse_mode_cleared = true;
            } else if mouse_mode
                && sent.elapsed() < std::time::Duration::from_secs(2)
            {
                self.mouse_echo = Some((echo, sent));
            }
        }
        self.last_content()
    }

    pub fn last_content(&self) -> &RenderableContent {
        &self.last_content
    }

    /// A no-lock snapshot updated by `TerminalView` after input and resize.
    pub fn scrollback_state(&self) -> ScrollbackState {
        ScrollbackState::from_content(self.last_content())
    }

    /// Apply a bounded history limit to both normal and alternate-screen state.
    /// Alacritty truncates older lines immediately when the limit shrinks.
    pub fn set_scrollback_lines(&mut self, lines: usize) {
        self.term.lock().set_options(term::Config {
            scrolling_history: lines.min(100_000),
            osc52: term::Osc52::CopyPaste,
            ..term::Config::default()
        });
        self.clear_search();
        self.sync();
    }

    /// Accessible text for the currently displayed viewport, including scrolling.
    pub fn visible_text(&self) -> String {
        let content = &self.last_content;
        let mut output = String::new();
        let mut line = String::new();
        let mut current = None;
        for indexed in &content.cells {
            if current.is_some_and(|row| row != indexed.point.line) {
                output.push_str(line.trim_end());
                output.push('\n');
                line.clear();
            }
            current = Some(indexed.point.line);
            push_cell_text(&mut line, &indexed.cell);
        }
        if current.is_some() {
            output.push_str(line.trim_end());
            output.push('\n');
        }
        output
    }

    /// The displayed rows, each with a flag per character: true where the
    /// cell is drawn in ANSI blue (text or background), the color `ls
    /// --color` and PowerShell give folders.
    pub fn screen_rows(&self) -> Vec<(String, Vec<bool>)> {
        let blue = |color: &Color| {
            matches!(
                color,
                Color::Named(
                    alacritty_terminal::vte::ansi::NamedColor::Blue
                        | alacritty_terminal::vte::ansi::NamedColor::BrightBlue
                ) | Color::Indexed(4 | 12)
            )
        };
        let mut rows: Vec<(String, Vec<bool>)> = Vec::new();
        let mut current = None;
        for indexed in &self.last_content.cells {
            if current != Some(indexed.point.line) {
                current = Some(indexed.point.line);
                rows.push(Default::default());
            }
            let cell = &indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let row = rows.last_mut().expect("a row was pushed");
            row.0.push(if cell.c == '\0' { ' ' } else { cell.c });
            row.1.push(blue(&cell.fg) || blue(&cell.bg));
        }
        rows
    }

    /// Copy a bounded plain-text tail of the retained grid. This reads only
    /// the requested rows under the parser lock; it never reads the PTY.
    pub fn plain_text_tail(&self, max_chars: usize) -> String {
        let limit = max_chars.min(200_000);
        if limit == 0 {
            return String::new();
        }
        let term = self.term.lock();
        let grid = term.grid();
        let columns = grid.columns();
        if columns == 0 {
            return String::new();
        }
        let history = grid.history_size();
        let screen = grid.screen_lines();
        // Lines run from -history through screen - 1. Read them newest first:
        // most are shorter than the pane, so the limit is only known then.
        let mut lines = Vec::new();
        let mut chars = 0;
        for row in (-(history as i32)..screen as i32).rev() {
            let mut line = String::with_capacity(columns);
            for column in 0..columns {
                push_cell_text(
                    &mut line,
                    grid.index(Point::new(Line(row), Column(column))),
                );
            }
            line.truncate(line.trim_end().len());
            line.push('\n');
            chars += line.chars().count();
            lines.push(line);
            if chars >= limit {
                break;
            }
        }
        let output: String = lines.into_iter().rev().collect();
        let mut chars: Vec<char> = output.chars().rev().take(limit).collect();
        chars.reverse();
        chars.into_iter().collect()
    }

    fn process_link_action(
        &mut self,
        terminal: &Term<EventProxy>,
        link_action: LinkAction,
        point: Point,
    ) {
        match link_action {
            LinkAction::Hover => {
                self.last_content.hovered_hyperlink = self.regex_match_at(
                    terminal,
                    point,
                    &mut self.url_regex.clone(),
                );
            },
            LinkAction::Clear => {
                self.last_content.hovered_hyperlink = None;
            },
            LinkAction::Open => {
                self.open_link(terminal);
            },
        };
    }

    fn open_link(&self, terminal: &Term<EventProxy>) {
        if self.is_virtual() {
            return;
        }
        if let Some(range) = &self.last_content.hovered_hyperlink {
            let start = range.start();
            let end = range.end();

            let grid = terminal.grid();
            let mut url = String::from(grid.index(*start).c);
            for indexed in grid.iter_from(*start) {
                // The second half of a wide character is not part of the link.
                if !indexed.flags.intersects(
                    Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
                ) {
                    url.push(indexed.c);
                }
                if indexed.point == *end {
                    break;
                }
            }

            // Terminal output is untrusted. Only hand web/mail links to the OS:
            // on Windows a file:// or custom-scheme link can launch programs.
            if !is_safe_link(&url) {
                return;
            }
            // A failed launch must not take every open terminal down with it.
            let _ = open::that_detached(url);
        }
    }

    fn process_mouse_report(
        &mut self,
        button: MouseButton,
        modifiers: Modifiers,
        point: Point,
        pressed: bool,
    ) {
        let mut mods = 0;
        if modifiers.contains(Modifiers::SHIFT) {
            mods += 4;
        }
        if modifiers.contains(Modifiers::ALT) {
            mods += 8;
        }
        if modifiers.contains(Modifiers::COMMAND) {
            mods += 16;
        }

        match MouseMode::from(self.last_content().terminal_mode) {
            MouseMode::Sgr => {
                self.sgr_mouse_report(point, button as u8 + mods, pressed)
            },
            MouseMode::Normal(is_utf8) => {
                if pressed {
                    self.normal_mouse_report(
                        point,
                        button as u8 + mods,
                        is_utf8,
                    )
                } else {
                    self.normal_mouse_report(point, 3 + mods, is_utf8)
                }
            },
        }
    }

    fn sgr_mouse_report(&mut self, point: Point, button: u8, pressed: bool) {
        let c = if pressed { 'M' } else { 'm' };
        // Clicks only: a shell that echoes `0;67;23` back is not reading them.
        if button & !(4 | 8 | 16) < 3 {
            self.mouse_echo = Some((
                format!("{};{};{}", button, point.column + 1, point.line + 1),
                std::time::Instant::now(),
            ));
        }

        let msg = format!(
            "\x1b[<{};{};{}{}",
            button,
            point.column + 1,
            point.line + 1,
            c
        );

        self.write(msg.as_bytes().to_vec());
    }

    fn normal_mouse_report(&self, point: Point, button: u8, is_utf8: bool) {
        let Point { line, column } = point;
        let max_point = if is_utf8 { 2015 } else { 223 };

        if line >= max_point || column >= max_point {
            return;
        }

        let mut msg = vec![b'\x1b', b'[', b'M', 32 + button];

        let mouse_pos_encode = |pos: usize| -> Vec<u8> {
            let pos = 32 + 1 + pos;
            let first = 0xC0 + pos / 64;
            let second = 0x80 + (pos & 63);
            vec![first as u8, second as u8]
        };

        if is_utf8 && column >= Column(95) {
            msg.append(&mut mouse_pos_encode(column.0));
        } else {
            msg.push(32 + 1 + column.0 as u8);
        }

        if is_utf8 && line >= 95 {
            msg.append(&mut mouse_pos_encode(line.0 as usize));
        } else {
            msg.push(32 + 1 + line.0 as u8);
        }

        self.write(msg);
    }

    fn start_selection(
        &mut self,
        terminal: &mut Term<EventProxy>,
        selection_type: SelectionType,
        x: f32,
        y: f32,
    ) {
        let location = Self::selection_point(
            x,
            y,
            &self.size,
            terminal.grid().display_offset(),
        );
        terminal.selection = Some(Selection::new(
            selection_type,
            location,
            self.selection_side(x),
        ));
    }

    fn update_selection(
        &mut self,
        terminal: &mut Term<EventProxy>,
        x: f32,
        y: f32,
    ) {
        let display_offset = terminal.grid().display_offset();
        if let Some(ref mut selection) = terminal.selection {
            let location =
                Self::selection_point(x, y, &self.size, display_offset);
            selection.update(location, self.selection_side(x));
        }
    }

    fn selection_side(&self, x: f32) -> Side {
        selection_side(x, &self.size)
    }

    fn resize(
        &mut self,
        terminal: &mut Term<EventProxy>,
        layout_size: Size,
        font_size: Size,
    ) {
        if layout_size == self.size.layout_size
            && font_size.width as u16 == self.size.cell_width
            && font_size.height as u16 == self.size.cell_height
        {
            return;
        }

        let lines = (layout_size.height / font_size.height.floor()) as u16;
        let cols = (layout_size.width / font_size.width.floor()) as u16;
        // As Alacritty's MIN_COLUMNS: a wide character needs two cells.
        if lines > 0 && cols > 1 {
            let changed = self.size.num_cols != cols
                || self.size.num_lines != lines
                || self.size.cell_height != font_size.height as u16
                || self.size.cell_width != font_size.width as u16;
            self.size = TerminalSize {
                layout_size,
                cell_height: font_size.height as u16,
                cell_width: font_size.width as u16,
                num_lines: lines,
                num_cols: cols,
            };

            if changed {
                if let Some(notifier) = &mut self.notifier {
                    notifier.on_resize(self.size.into());
                }
                terminal.resize(TermSize::new(
                    self.size.num_cols as usize,
                    self.size.num_lines as usize,
                ));
            }
        }
    }

    fn write<I: Into<Cow<'static, [u8]>>>(&self, input: I) {
        if let Some(notifier) = &self.notifier {
            notifier.notify(input);
        }
    }

    fn scroll(&mut self, terminal: &mut Term<EventProxy>, delta_value: i32) {
        if delta_value != 0 {
            let scroll = Scroll::Delta(delta_value);
            if terminal
                .mode()
                .contains(TermMode::ALTERNATE_SCROLL | TermMode::ALT_SCREEN)
            {
                let line_cmd = if delta_value > 0 { b'A' } else { b'B' };
                let mut content = vec![];

                for _ in 0..delta_value.abs() {
                    content.push(0x1b);
                    content.push(b'O');
                    content.push(line_cmd);
                }

                self.write(content);
            } else {
                terminal.grid_mut().scroll_display(scroll);
            }
        }
    }

    /// Based on alacritty/src/display/hint.rs > regex_match_at
    /// Retrieve the match, if the specified point is inside the content matching the regex.
    fn regex_match_at(
        &self,
        terminal: &Term<EventProxy>,
        point: Point,
        regex: &mut RegexSearch,
    ) -> Option<Match> {
        let found = visible_regex_match_iter(terminal, regex)
            .find(|rm| rm.contains(&point))?;
        let trimmed = trim_link(terminal, found);
        trimmed.contains(&point).then_some(trimmed)
    }
}

/// Leave out the punctuation around a link, as Alacritty does: the closing
/// bracket in "(see https://a.test/b)" and the dot that ends a sentence.
/// Brackets opened inside the link stay ("/wiki/Rust_(language)").
fn trim_link<T>(term: &Term<T>, found: Match) -> Match {
    let grid = term.grid();
    let (start, end) = found.into_inner();
    let mut open = (0, 0);
    // The last character worth keeping so far.
    let mut last = start;
    let mut cells = grid.iter_from(start);
    let mut point = start;
    let mut character = grid[start].c;
    loop {
        match character {
            '(' => open.0 += 1,
            '[' => open.1 += 1,
            ')' if open.0 == 0 => break,
            ']' if open.1 == 0 => break,
            ')' => open.0 -= 1,
            ']' => open.1 -= 1,
            _ => {},
        }
        if !matches!(
            character,
            '.' | ',' | ':' | ';' | '?' | '!' | '(' | '[' | '\''
        ) {
            last = point;
        }
        if point >= end {
            break;
        }
        let Some(cell) = cells.next() else { break };
        point = cell.point;
        character = cell.c;
    }
    start..=last
}

fn selection_side(x: f32, size: &TerminalSize) -> Side {
    let cell_width = size.cell_width as usize;
    // Past the last column (the leftover strip, the scrollbar or outside the
    // pane) the whole last cell is meant, wherever the pointer is.
    if x as usize >= cell_width * size.num_cols as usize {
        return Side::Right;
    }
    let half_cell_width = (size.cell_width as f32 / 2.0) as usize;
    if x as usize % cell_width > half_cell_width {
        Side::Right
    } else {
        Side::Left
    }
}

fn disable_mouse_modes<T: EventListener>(terminal: &mut Term<T>) {
    for mode in [
        NamedPrivateMode::ReportMouseClicks,
        NamedPrivateMode::ReportCellMouseMotion,
        NamedPrivateMode::ReportAllMouseMotion,
        NamedPrivateMode::SgrMouse,
        NamedPrivateMode::Utf8Mouse,
    ] {
        terminal.unset_private_mode(PrivateMode::Named(mode));
    }
}

/// Whether the cursor row or the row above shows `needle` as plain text.
fn cursor_rows_contain<T>(terminal: &Term<T>, needle: &str) -> bool {
    let grid = terminal.grid();
    let cursor_line = grid.cursor.point.line;
    let columns = grid.columns();
    let mut text = String::new();
    for line in [cursor_line - 1, cursor_line] {
        if line < Line(0) {
            continue;
        }
        let row = &grid[line];
        for column in 0..columns {
            text.push(row[Column(column)].c);
        }
    }
    text.contains(needle)
}

/// Copied from alacritty/src/display/hint.rs:
/// Iterate over all visible regex matches.
fn visible_regex_match_iter<'a>(
    term: &'a Term<EventProxy>,
    regex: &'a mut RegexSearch,
) -> impl Iterator<Item = Match> + 'a {
    let viewport_start = Line(-(term.grid().display_offset() as i32));
    let viewport_end = viewport_start + term.bottommost_line();
    let mut start =
        term.line_search_left(Point::new(viewport_start, Column(0)));
    let mut end = term.line_search_right(Point::new(viewport_end, Column(0)));
    start.line = start.line.max(viewport_start - 100);
    end.line = end.line.min(viewport_end + 100);

    RegexIter::new(start, end, Direction::Right, term, regex)
        .skip_while(move |rm| rm.end().line < viewport_start)
        .take_while(move |rm| rm.start().line <= viewport_end)
}

fn collect_search_matches<T>(
    term: &Term<T>,
    query: &str,
) -> std::result::Result<Vec<Match>, String> {
    if query.is_empty() || term.grid().columns() == 0 {
        return Ok(Vec::new());
    }

    let mut regex =
        RegexSearch::new(query).map_err(|error| error.to_string())?;
    let grid = term.grid();
    let start = Point::new(grid.topmost_line(), Column(0));
    let end = Point::new(grid.bottommost_line(), grid.last_column());
    Ok(
        RegexIter::new(start, end, Direction::Right, term, &mut regex)
            .collect(),
    )
}

fn next_search_index(
    current: Option<usize>,
    count: usize,
    forward: bool,
) -> usize {
    debug_assert!(count > 0);
    match (current, forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(index), true) => (index + 1) % count,
        (Some(0), false) => count - 1,
        (Some(index), false) => (index - 1) % count,
    }
}

fn scroll_to_search_match<T: EventListener>(
    term: &mut Term<T>,
    matched: &Match,
) {
    let grid = term.grid();
    let half_viewport = (grid.screen_lines() / 2) as i32;
    let top_line = matched.start().line.0 - half_viewport;
    let target_offset = (-top_line).clamp(0, grid.history_size() as i32);
    let delta = target_offset - grid.display_offset() as i32;
    if delta != 0 {
        term.scroll_display(Scroll::Delta(delta));
    }
}

/// Schemes a click may pass to the OS handler.
fn is_safe_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

#[cfg(test)]
mod link_tests {
    #[test]
    fn only_web_and_mail_links_open() {
        for safe in [
            "https://example.com/a?b",
            "HTTP://x.test",
            "mailto:a@b.test",
        ] {
            assert!(super::is_safe_link(safe), "{safe}");
        }
        for unsafe_link in [
            "file:///C:/Windows/System32/calc.exe",
            "ssh:evil",
            "ms-msdt:/id",
            "git://x",
            "magnet:?x",
        ] {
            assert!(!super::is_safe_link(unsafe_link), "{unsafe_link}");
        }
    }
}

fn select_all_in_term<T>(term: &mut Term<T>) {
    let grid = term.grid();
    let start = Point::new(grid.topmost_line(), Column(0));
    let end = Point::new(grid.bottommost_line(), grid.last_column());
    let mut selection =
        Selection::new(AlacrittySelectionType::Lines, start, Side::Left);
    selection.update(end, Side::Right);
    term.selection = Some(selection);
}

fn clear_visible_screen<T: EventListener>(term: &mut Term<T>) {
    term.scroll_display(Scroll::Bottom);
    term.grid_mut().clear_viewport::<Color>();
    term.selection = None;
}

fn visible_search_highlights<T>(
    term: &Term<T>,
    matches: &[Match],
    current: Option<usize>,
) -> (HashSet<(i32, usize)>, HashSet<(i32, usize)>) {
    let grid = term.grid();
    let viewport_start = -(grid.display_offset() as i32);
    let viewport_end = viewport_start + grid.screen_lines() as i32 - 1;
    let mut highlights = HashSet::new();
    let mut current_highlights = HashSet::new();

    let first_visible = matches
        .partition_point(|matched| matched.end().line.0 < viewport_start);
    for (index, matched) in matches.iter().enumerate().skip(first_visible) {
        if matched.start().line.0 > viewport_end {
            break;
        }
        let target = if current == Some(index) {
            &mut current_highlights
        } else {
            &mut highlights
        };
        let first = matched.start();
        let last = matched.end();
        let first_line = first.line.0.max(viewport_start);
        let last_line = last.line.0.min(viewport_end);
        if first_line > last_line {
            continue;
        }

        for line in first_line..=last_line {
            let start_column = if line == first.line.0 {
                first.column.0
            } else {
                0
            };
            let end_column = if line == last.line.0 {
                last.column.0
            } else {
                grid.last_column().0
            };
            for column in start_column..=end_column {
                target.insert((line, column));
            }
        }
    }

    (highlights, current_highlights)
}

pub struct RenderableContent {
    /// Visible cells in display order (top-left to bottom-right). Points use
    /// grid coordinates, so scrolled-back rows have negative lines.
    pub cells: Vec<Indexed<Cell>>,
    pub cursor_point: Point,
    pub cursor_style: CursorStyle,
    pub display_offset: usize,
    pub history_size: usize,
    pub screen_lines: usize,
    pub columns: usize,
    pub hovered_hyperlink: Option<RangeInclusive<Point>>,
    pub selectable_range: Option<SelectionRange>,
    pub cursor: Cell,
    pub terminal_mode: TermMode,
    pub terminal_size: TerminalSize,
    pub search_highlights: HashSet<(i32, usize)>,
    pub current_search_highlights: HashSet<(i32, usize)>,
}

impl Default for RenderableContent {
    fn default() -> Self {
        Self {
            cells: Vec::new(),
            cursor_point: Point::default(),
            cursor_style: CursorStyle::default(),
            display_offset: 0,
            history_size: 0,
            screen_lines: 0,
            columns: 0,
            hovered_hyperlink: None,
            selectable_range: None,
            cursor: Cell::default(),
            terminal_mode: TermMode::empty(),
            terminal_size: TerminalSize::default(),
            search_highlights: HashSet::new(),
            current_search_highlights: HashSet::new(),
        }
    }
}

impl RenderableContent {
    /// Refresh the viewport fields from `grid`. Cost scales with the visible
    /// screen, not with retained scrollback.
    fn snapshot_viewport(&mut self, grid: &Grid<Cell>) {
        self.cells.clear();
        self.cells
            .extend(grid.display_iter().map(|indexed| Indexed {
                point: indexed.point,
                cell: indexed.cell.clone(),
            }));
        self.cursor_point = grid.cursor.point;
        self.display_offset = grid.display_offset();
        self.history_size = grid.history_size();
        self.screen_lines = grid.screen_lines();
        self.columns = grid.columns();
    }
}

fn push_cell_text(line: &mut String, cell: &Cell) {
    if !cell
        .flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        && cell.c != '\0'
    {
        line.push(cell.c);
        for ch in cell.zerowidth().into_iter().flatten() {
            line.push(*ch);
        }
    }
}

impl Drop for TerminalBackend {
    fn drop(&mut self) {
        if let Some(notifier) = &self.notifier {
            let _ = notifier.0.send(Msg::Shutdown);
        }
    }
}

#[cfg(windows)]
impl TerminalBackend {
    /// Identity of the shell launched by this backend, for bounded lifecycle checks.
    pub fn child_process_id(&self) -> Option<std::num::NonZeroU32> {
        self.child_process_id
    }
}

#[derive(Clone)]
pub struct EventProxy(mpsc::Sender<Event>, Arc<AtomicBool>);

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        self.1.store(true, Ordering::Release);
        let _ = self.0.send(event);
    }
}

#[cfg(test)]
mod virtual_backend_tests {
    use super::*;

    #[test]
    fn virtual_grid_has_real_ansi_selection_search_and_no_pty_or_sensitive_sink(
    ) {
        let writes = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let observed = Arc::clone(&writes);
        let mut backend = TerminalBackend::new_virtual(
            42,
            Arc::new(move |bytes| {
                observed.lock().unwrap().extend_from_slice(bytes)
            }),
        );
        assert!(backend.is_virtual());
        #[cfg(windows)]
        assert!(backend.child_process_id().is_none());
        backend.feed_virtual_output(
            "\x1b[31mvirtual red\x1b[0m 🦇\r\n".as_bytes(),
        );
        backend.sync();
        assert!(backend.plain_text_tail(4096).contains("virtual red"));
        // Folder-colored (ANSI blue) cells are flagged for the app.
        backend.feed_virtual_output(
            b"[1;34mdocs[0m  a.txt
",
        );
        backend.sync();
        let rows = backend.screen_rows();
        let (text, blue) = rows
            .iter()
            .find(|(text, _)| text.starts_with("docs"))
            .expect("the listing row");
        assert_eq!(text.chars().count(), blue.len());
        assert!(blue[..4].iter().all(|on| *on) && !blue[4..].contains(&true));
        assert_eq!(backend.search_next("virtual red").unwrap(), Some((1, 1)));
        backend.select_all();
        assert!(backend.selectable_content().contains("virtual red"));
        backend.process_command(BackendCommand::Resize(
            Size::new(640.0, 320.0),
            Size::new(8.0, 16.0),
        ));
        assert_eq!(backend.columns(), 80);
        backend.process_command(BackendCommand::Write(b"pwd\r".to_vec()));
        backend.process_command(BackendCommand::WriteSensitive(
            SensitiveInput::new(b"never-send-this-key".to_vec()),
        ));
        backend.reply_to_pty_event(
            &Event::PtyWrite("protocol-not-command".into()),
            None,
        );
        assert_eq!(*writes.lock().unwrap(), b"pwd\r");
    }

    #[test]
    fn echoed_click_report_turns_off_stale_mouse_reporting() {
        let mut backend = TerminalBackend::new_virtual(7, Arc::new(|_| {}));
        backend.process_command(BackendCommand::Resize(
            Size::new(640.0, 320.0),
            Size::new(8.0, 16.0),
        ));
        backend.feed_virtual_output(b"\x1b[?1000h\x1b[?1006h$ ");
        backend.sync();
        assert!(backend.scrollback_state().mouse_reporting);
        backend.process_command(BackendCommand::MouseReport(
            MouseButton::LeftButton,
            Modifiers::NONE,
            Point::new(Line(1), Column(4)),
            true,
        ));
        // A program that reads reports prints nothing: mode stays on.
        backend.feed_virtual_output(b"ok");
        backend.sync();
        assert!(backend.scrollback_state().mouse_reporting);
        assert!(!backend.take_stale_mouse_notice());
        // The shell typing the report back means nobody is reading them.
        backend.feed_virtual_output(b"0;5;2M");
        backend.sync();
        assert!(!backend.scrollback_state().mouse_reporting);
        assert!(backend.take_stale_mouse_notice());
        assert!(!backend.take_stale_mouse_notice());

        backend.feed_virtual_output(b"\x1b[?1002h\x1b[?1006h");
        backend.sync();
        assert!(backend.scrollback_state().mouse_reporting);
        backend.reset_mouse_modes();
        assert!(!backend.scrollback_state().mouse_reporting);
    }
}

#[cfg(test)]
mod scrollback_tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::test::mock_term;

    #[test]
    fn snapshot_tracks_retained_grid_offset_and_mode() {
        let mut grid = Grid::<Cell>::new(24, 80, 100);
        let mut content = RenderableContent::default();
        content.snapshot_viewport(&grid);
        assert!(!ScrollbackState::from_content(&content).available());
        assert_eq!(content.cells.len(), 24 * 80);
        grid.scroll_up::<Color>(&(Line(0)..Line(24)), 60);
        content.snapshot_viewport(&grid);
        let state = ScrollbackState::from_content(&content);
        assert_eq!(state.viewport_lines, 24);
        assert_eq!(state.history_lines, 60);
        assert_eq!(state.display_offset, 0);
        grid.scroll_display(Scroll::Top);
        content.snapshot_viewport(&grid);
        assert_eq!(ScrollbackState::from_content(&content).display_offset, 60);
        // Scrolled-back cells keep grid coordinates for selection/search.
        assert_eq!(content.cells[0].point, Point::new(Line(-60), Column(0)));
        assert_eq!(content.cells.len(), 24 * 80);
        grid.update_history(10);
        content.snapshot_viewport(&grid);
        let truncated = ScrollbackState::from_content(&content);
        assert_eq!(truncated.history_lines, 10);
        assert_eq!(truncated.display_offset, 10);
        content.terminal_mode =
            TermMode::ALT_SCREEN | TermMode::MOUSE_REPORT_CLICK;
        assert!(!ScrollbackState::from_content(&content).available());
        grid.clear_history();
        content.snapshot_viewport(&grid);
        assert_eq!(ScrollbackState::from_content(&content).history_lines, 0);
    }

    #[test]
    fn snapshot_copies_only_the_viewport_and_text_tail_reads_history() {
        let mut backend = TerminalBackend::new_virtual(7, Arc::new(|_| {}));
        backend.set_scrollback_lines(1_000);
        for line in 0..500 {
            backend
                .feed_virtual_output(format!("history-{line}\r\n").as_bytes());
        }
        let content = backend.sync();
        assert!(content.history_size > 400);
        assert_eq!(content.cells.len(), content.screen_lines * content.columns);
        assert!(backend.visible_text().contains("history-499"));
        assert!(!backend.visible_text().contains("history-0\n"));
        let tail = backend.plain_text_tail(200_000);
        assert!(tail.contains("history-0\n"), "tail must include scrollback");
        assert!(tail.trim_end().ends_with("history-499"));
        // Short lines: the limit counts characters, not pane widths.
        let tail = backend.plain_text_tail(2_000);
        assert_eq!(tail.chars().count(), 2_000);
        assert!(tail.contains("history-400\n"), "{tail}");
        assert!(tail.trim_end().ends_with("history-499"));
    }

    #[test]
    fn search_matches_wrapped_wide_unicode_and_retained_scrollback() {
        let wrapped = mock_term("ab🦇\nX\r\nend");
        let matches = collect_search_matches(&wrapped, "🦇X").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].start(), &Point::new(Line(0), Column(2)));
        assert_eq!(matches[0].end(), &Point::new(Line(1), Column(0)));

        let size = TermSize::new(8, 2);
        let mut history = Term::new(
            term::Config {
                scrolling_history: 4,
                ..term::Config::default()
            },
            &size,
            VoidListener,
        );
        history
            .grid_mut()
            .scroll_up::<Color>(&(Line(0)..Line(2)), 1);
        for (column, character) in "older".chars().enumerate() {
            history.grid_mut()[Line(-1)][Column(column)].c = character;
        }
        let matches = collect_search_matches(&history, "older").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].start().line, Line(-1));
    }

    #[test]
    fn links_end_before_the_punctuation_around_them() {
        for (text, expected) in [
            ("(see https://a.test/b).", "https://a.test/b"),
            ("https://a.test/b, and", "https://a.test/b"),
            ("https://a.test/w_(x)", "https://a.test/w_(x)"),
            ("[https://a.test/b](x)", "https://a.test/b"),
            ("'https://a.test/?a=1&b=2'!", "https://a.test/?a=1&b=2"),
            ("https://a.test/", "https://a.test/"),
        ] {
            let term = mock_term(text);
            let found = collect_search_matches(&term, r"https://[^\s]+")
                .unwrap()
                .remove(0);
            let trimmed = trim_link(&term, found);
            let link: String = (trimmed.start().column.0
                ..=trimmed.end().column.0)
                .map(|column| term.grid()[Line(0)][Column(column)].c)
                .collect();
            assert_eq!(link, expected, "{text}");
        }
    }

    #[test]
    fn dragging_past_the_right_edge_keeps_the_last_character() {
        let size = TerminalSize {
            cell_width: 10,
            cell_height: 20,
            num_cols: 8,
            num_lines: 2,
            layout_size: Size::new(88.0, 40.0),
        };
        assert_eq!(selection_side(71.0, &size), Side::Left);
        assert_eq!(selection_side(78.0, &size), Side::Right);
        for x in [80.0, 81.0, 87.0, 92.0, 500.0] {
            assert_eq!(selection_side(x, &size), Side::Right, "{x}");
        }
        assert_eq!(selection_side(-5.0, &size), Side::Left);
    }

    #[test]
    fn search_navigation_wraps_at_both_ends() {
        assert_eq!(next_search_index(None, 3, true), 0);
        assert_eq!(next_search_index(None, 3, false), 2);
        assert_eq!(next_search_index(Some(2), 3, true), 0);
        assert_eq!(next_search_index(Some(0), 3, false), 2);
        assert_eq!(next_search_index(Some(1), 3, false), 0);
    }

    #[test]
    fn padded_full_width_rows_copy_as_separate_lines() {
        // A TUI paints each row to the last column; the row wraps on a blank.
        let size = TermSize::new(8, 3);
        let mut terminal =
            Term::new(term::Config::default(), &size, VoidListener);
        for (line, word) in ["ab", "cd", "ef"].iter().enumerate() {
            let row = &mut terminal.grid_mut()[Line(line as i32)];
            for (column, character) in word.chars().enumerate() {
                row[Column(column)].c = character;
            }
            for column in word.len()..8 {
                row[Column(column)].c = ' ';
                row[Column(column)].bg = Color::Indexed(4);
            }
            if line < 2 {
                row[Column(7)].flags.insert(term::cell::Flags::WRAPLINE);
            }
        }
        select_all_in_term(&mut terminal);
        assert_eq!(terminal.selection_to_string().unwrap(), "ab\ncd\nef\n");
    }

    #[test]
    fn select_all_covers_retained_buffer_and_clear_keeps_terminal_state() {
        let size = TermSize::new(8, 2);
        let mut terminal = Term::new(
            term::Config {
                scrolling_history: 4,
                ..term::Config::default()
            },
            &size,
            VoidListener,
        );
        terminal
            .grid_mut()
            .scroll_up::<Color>(&(Line(0)..Line(2)), 1);
        for (column, character) in "older".chars().enumerate() {
            terminal.grid_mut()[Line(-1)][Column(column)].c = character;
        }
        for (line, text) in [(0, "first"), (1, "second")] {
            for (column, character) in text.chars().enumerate() {
                terminal.grid_mut()[Line(line)][Column(column)].c = character;
            }
        }

        select_all_in_term(&mut terminal);
        let selected = terminal.selection_to_string().unwrap();
        assert!(selected.contains("older"));
        assert!(selected.contains("first"));
        assert!(selected.contains("second"));

        clear_visible_screen(&mut terminal);
        assert!(terminal.selection.is_none());
        assert!(terminal.grid().history_size() > 0);
        assert!(terminal.grid().display_iter().all(|cell| cell.c == ' '));
        assert_eq!(
            collect_search_matches(&terminal, "first").unwrap().len(),
            1
        );
    }

    #[test]
    fn search_rejects_invalid_regex_and_empty_query() {
        let terminal = mock_term("content");
        assert!(collect_search_matches(&terminal, "[").is_err());
        assert!(collect_search_matches(&terminal, "").unwrap().is_empty());
    }
}

#[cfg(test)]
mod input_recovery_tests {
    use super::*;

    #[test]
    fn parser_requests_include_status_color_size_and_safe_clipboard_replies() {
        let (tx, rx) = mpsc::channel();
        let proxy = EventProxy(tx, Arc::new(AtomicBool::new(true)));
        let mut terminal = Term::new(
            term::Config {
                osc52: term::Osc52::CopyPaste,
                ..term::Config::default()
            },
            &TermSize::new(80, 24),
            proxy,
        );
        let mut parser: alacritty_terminal::vte::ansi::Processor =
            Default::default();
        parser.advance(
            &mut terminal,
            b"\x1b[5n\x1b[6n\x1b[c\x1b]11;?\x07\x1b[18t\x1b]52;c;?\x07",
        );
        let mut replies = Vec::new();
        let size = WindowSize {
            num_lines: 24,
            num_cols: 80,
            cell_width: 8,
            cell_height: 16,
        };
        for event in rx.try_iter() {
            match event {
                Event::PtyWrite(reply) => replies.push(reply),
                Event::ColorRequest(index, formatter) => {
                    assert_eq!(index, 257);
                    replies.push(formatter(
                        alacritty_terminal::vte::ansi::Rgb {
                            r: 0x12,
                            g: 0x34,
                            b: 0x56,
                        },
                    ));
                },
                Event::TextAreaSizeRequest(formatter) => {
                    replies.push(formatter(size))
                },
                Event::ClipboardLoad(_, formatter) => {
                    replies.push(formatter(""))
                },
                _ => {},
            }
        }
        for expected in [
            "\x1b[0n",
            "\x1b[1;1R",
            "\x1b[?6c",
            "\x1b]11;rgb:1212/3434/5656\x07",
            "\x1b[8;24;80t",
            "\x1b]52;c;\x07",
        ] {
            assert!(
                replies.iter().any(|reply| reply == expected),
                "missing {expected:?}: {replies:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "holds an owned ConPTY parser lock to check keyboard/idle latency"]
    fn keyboard_and_idle_frames_do_not_wait_for_parser_lock() {
        use std::time::{Duration, Instant};
        let (tx, _rx) = mpsc::channel();
        let mut backend = TerminalBackend::new(
            900_001,
            egui::Context::default(),
            tx,
            BackendSettings {
                shell: "powershell.exe".into(),
                args: vec![
                    "-NoLogo".into(),
                    "-NoProfile".into(),
                    "-Command".into(),
                    "Start-Sleep -Seconds 30".into(),
                ],
                working_directory: None,
                env: Default::default(),
            },
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        backend.sync();
        let term = backend.term.clone();
        let (locked_tx, locked_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _guard = term.lock();
            locked_tx.send(()).unwrap();
            // Bound a failing old implementation so it cannot hang the suite.
            let _ = release_rx.recv_timeout(Duration::from_secs(3));
        });
        locked_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let started = Instant::now();
        backend.sync();
        backend.process_command(BackendCommand::Resize(
            Size::default(),
            Size::new(1.0, 1.0),
        ));
        backend.process_command(BackendCommand::Write(vec![3]));
        let elapsed = started.elapsed();
        let _ = release_tx.send(());
        worker.join().unwrap();
        assert!(
            elapsed < Duration::from_millis(100),
            "keyboard blocked on the parser for {elapsed:?}"
        );
        assert!(backend.scroll_to_bottom_pending);
        backend.sync();
        assert!(!backend.scroll_to_bottom_pending);
        println!("parser lock held; cached paint, unchanged resize and keyboard enqueue={}us", elapsed.as_micros());
    }
}
