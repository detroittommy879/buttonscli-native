# Agent quick start

- **Changing UI, looks, themes, shaders or bundles?** Read "Before you change UI, looks, themes, shaders or bundles" below first.
- Keep replies and work logs short. Default new web surfaces to dark mode.
- Check `git status --short --branch`, fetch origin, and inspect existing commits/PRs
  before editing. Preserve unrelated work. Make focused local commits.
- Log changes, failed approaches and validation in
  `.private/dev-notes/logs/BUGFIX-LOG-YYYY-MM-DD.md` (gitignored, local only).
  Read recent logs there first, if present, before retrying a fix.
- **Update this file when a new project-specific trap or useful shortcut is found**:
  anything an agent would otherwise rediscover (locations, state rules, commands).
- `docs/` is for users; `docs/dev/` for contributors (build, architecture, flags).
  The docs site (`site/`, Astro + Starlight, `site/README.md`) is generated from
  `docs/guide/`: edit there, never `site/src/content/docs/`. Translations go in
  `docs/guide/i18n/<locale>/`, screenshots in `docs/guide/images[/<locale>]/`;
  check with `npm run build` in `site/`.
  Plans, audits, reviews and AI work logs go in `.private/dev-notes/`, never `docs/`.
- Files mix CRLF and LF. Preserve each file's endings: the Edit tool does; Python
  edits need `io.open(..., newline='')`, or matches fail/endings change. Use raw
  strings for regex text in Python edits: `"\b"` writes a backspace byte.
- This is the only instruction file: `CLAUDE.md` just imports it.
- Commit subjects use Conventional Commits; release numbers are computed from them.
  See **Versions and commits** below.

## Before you change UI, looks, themes, shaders or bundles

This file is the one place every agent reads, so the rules live here. Notes
under `.private/` are local only. Full detail (storage tables, the transition
table, the editor): `docs/dev/LOOK-STATE.md`.

1. **Find the one owner first.** Before adding a field, look for the fact that
   already exists (`preferences.*`, `theme_overrides`, `pane_fonts`, the theme
   file, the bundle). Derive the rest. Never store the same color or font in a
   second place.
2. **Every look change goes through `change_look`** (`src/app/apply_look.rs`,
   or a wrapper: `apply_look`, `apply_theme`, `set_theme_all`,
   `set_theme_for_tab`, `use_shared_look`, `apply_theme_bundle`). It settles
   the editor, writes the fields, records the change with its source (look
   history, undo, logs) and saves. New code never writes `theme_id`,
   `*_theme_id`, `theme_overrides`, `pane_fonts` or the bar
   `*_background_override` fields directly; a pane gets a saved look only via
   `put_pane_look`. A new action is a new `look_actions::LookAction`.
3. **Never lose an edit.** `change_look` calls `settle_pane_draft` first
   (it keeps an edited draft, pane or shared, in a hidden "kept edit" file). Change the editor target only with
   `retarget_theme_editor`. End a draft only with `settle_pane_draft` or
   `discard_theme_editor_session`. Editor state is `theme_editor`
   (`src/app/editor_session.rs`: target, status, `session:
   Option<EditorSession>`). **Previews never write state**: the live preview
   is `EditorSession::preview`, an overlay that `resolve_pane_look`,
   `shared_source` (shared terminal/app theme), `colors` and
   `pane_divider_style` draw on top. Never put a preview into
   `preferences`, `theme_overrides` or the catalog; saving applies the
   saved file via `change_look(LookChange::SaveEdit)`.
4. **Calm and the live switches are the user's.** `LIVE_SWITCHES` (Calm,
   shaders on, advanced effects, focused pane only) never come from a theme's
   `nativeAppearance`. Only the user's own controls change them (the Calm
   button, Look presets, the switches); Apply leaves Calm alone.
5. **Key per-pane state by PTY ID.** Bundles and `pane_looks` are keyed by
   slot, never by tab index.
6. **Save compatibly.** New `Preferences` or theme/bundle fields are additive:
   `#[serde(default)]`, skipped when empty. Old files must still load.
   `normalize` never drops user data; refuse the save instead. A change that
   stops old files loading is breaking (see Versions and commits).
7. **Label what the control acts on.** Show the edit target
   (`edit_target_theme`), not the shared theme name. Tooltips say exactly what
   the button changes.
8. **Tests follow real transitions.** Add the action to
   `look_actions::LookAction` (the table test
   `every_look_action_from_every_state_is_consistent` then requires its
   effect) and any new starting state to `STARTS`, for each new
   button or starting state. Drive the editor across frames with
   `color_adjust::tests::Frames`. Update the tables in `docs/dev/LOOK-STATE.md`.
9. **Visible text is translated.** Wrap user-visible strings the way the
   neighboring code does, and run `python scripts/test_audit_i18n.py` (see
   Validation and traps).
10. **Keep shared code wasm-safe.** `app`, `settings`, `theme`, `fonts`, `i18n`,
    `features` and `shortcuts` also build for wasm: run the wasm clippy command.
11. **Look at it.** For anything visual, run an isolated app (a scratch
    `USERPROFILE`, never the user's profile), check it in a screenshot, and say
    in the final message what you did not check.
12. **Explain it.** A new or renamed button, menu or Settings tab needs its text
    in `src/app/help_topics.rs` (help mode and the tour). `help_mode` tests name
    what is missing or stale.
13. **Log it.** User-visible changes go in `CHANGELOG.md` under
    `## Unreleased`. Failed approaches and validation go in
    `.private/dev-notes/logs/`.

## Where to do a thing (looks)

| To… | Use | Never |
| --- | --- | --- |
| Change a theme, bundle, Shuffle step, preset | `change_look` or its wrappers (`apply_look`, `apply_theme`, `set_theme_all`, `set_theme_for_tab`, `use_shared_look`, `apply_theme_bundle`) | write `theme_id`, `*_theme_id`, `theme_overrides`, `pane_fonts` |
| Give a pane a saved look (slot, new tab, group) | `put_pane_look` | insert into `theme_overrides` |
| Read how a pane looks, and why | `resolve_pane_look`, `resolve_pane_font`, `explain_pane_look` | recompute Calm/strength yourself |
| Add a look button | a `LookAction` + the table test | a new private path |
| Let an agent or plugin change the look | `look_api.rs` (`LookRequest`, the request window); plugins get a `PluginLooks` handle | call `change_look` from a request without asking, or give a plugin the `LookDispatcher` |
| Undo, history, logs | `look_history.rs` (`record_look_change`, `undo_look_change`) | a second history |
| Check or upgrade a file | `look_format` (versions, validators), `file_repair` (AI fix) | ad hoc JSON checks |
| Keep a copy before overwriting | `storage::backups` (store does it) | delete without a copy |
| Save, update or fork a saved shader | `save_shader_to_list`, `fork_shader` (keyed by `CustomShader::id`; `same_as` / `same_code`) | match saved shaders by name |
| Write a theme file | `theme_files::save_theme_document` (sets `metadata.id` from the file name) | encode bytes and write them yourself |

## Big picture

ButtonsCLI Native: a Rust terminal workspace (egui/eframe 0.31 + wgpu) with tiled
shells, a clickable command dock, per-pane themes/fonts/shader backgrounds, and AI
theme/shader generation. Native builds own real PTYs via a patched Alacritty; the
`wasm32` build is a scripted demo (`web/`) and must never open a PTY.

- Entry: `src/main.rs` → eframe; `src/lib.rs` gates most modules to native. Code shared
  with the web demo (`app`, `settings`, `theme`, `fonts`, `i18n`, `features`,
  `shortcuts`) must stay wasm-compatible; check with the wasm clippy command.
- Terminal path: `src/terminal.rs` → `vendor/egui_term` (widget, input, mouse) →
  `vendor/alacritty_terminal` (PTY, parser, grid). Not a Cargo workspace: run
  `cargo test -p egui_term --lib` for the widget's own tests.
- Session dispatcher `src/session/` serves the UI and the loopback control API
  (`src/control/`, `docs/CONTROL-API.md`).
- Themes: `theme.rs` (five source IDs), `theme_files.rs`, `theme_generation.rs`,
  `shader_ai.rs`, `library.rs`; WGSL effects in `src/plugins/effects/`.
- AI: `src/assistant/` (providers, `chatgpt.rs`); gating in `src/features/`.

## Versions and commits

Semantic Versioning (`MAJOR.MINOR.PATCH`); details in `docs/dev/RELEASING.md`.

- Never edit the version in `Cargo.toml` to make a release. The *Release builds*
  workflow picks it: newest release tag + the bump read from commit subjects since
  then. `Cargo.toml` only holds a floor (raise it only for a planned jump; then run
  `cargo update -w --offline`, or `--locked` fails).
- Subject prefixes decide the bump, so pick them honestly:
  - `feat:` / `feat(scope):` a new user-visible capability → MINOR (1.4.2 → 1.5.0).
  - `fix:` bug fix; `perf:`, `refactor:`, `docs:`, `test:`, `ci:`, `chore:`,
    `assets:` → PATCH (1.4.2 → 1.4.3). Unprefixed subjects also count as PATCH.
  - Breaking → MAJOR (2.0.0): `feat!:`/`fix!:` or a `BREAKING CHANGE: …` line in
    the body. The workflow then stops until someone chooses `major`. Breaking means
    users must act: settings/profile files (`native.json`, profiles, saved tab
    groups) that no longer load without a migration, theme/bundle JSON that older
    files no longer satisfy, control API/MCP tool or `buttonsclictl` contracts,
    removed or renamed CLI flags. Never mark UI moves or new defaults breaking.
- Add user-visible changes to `CHANGELOG.md` under `## Unreleased`; the number is
  added when the release is published.
- `crate::BUILD_VERSION` is what the UI/`--version` show: release builds `1.4.2`;
  other builds `1.4.2+<commit>` (base: newer of `Cargo.toml` and the newest tag behind
  HEAD, `build.rs`). Never print `CARGO_PKG_VERSION` to users.

## Where things live

- `src/app.rs`: egui UI, tabs/panes, Settings, theme editor, native interaction tests.
- `src/autotile.rs`: pane membership/count; `src/layout.rs`: responsive capacity/window.
- `src/terminal.rs`: shell/session ownership; `vendor/egui_term`: terminal widget/input;
  `vendor/alacritty_terminal`: patched PTY/parser. These forks contain required fixes.
- `src/settings.rs`: persisted preferences/defaults/normalization; `src/storage/`: atomic
  profile storage and optional legacy import. Browser builds use a scripted demo.
- `src/app.rs` is ~23k lines: grep for the function, never read it whole. New
  self-contained features go in `src/app/<name>.rs` (`impl ButtonsApp`, `use super::*`).
- Debug-only UI (Settings → Debug, `src/app/power.rs`) is gated by
  `power::debug_tools_available()`: debug builds, or `"debug": true` /
  `"enable_all": true` in `~/.buttonscli-native/feature-flags.json`. Put new
  diagnostics and test toggles there instead of inventing another gate.
  Settings → Gallery (`src/app/gallery.rs`, same gate) pages shaders/themes
  four at a time; picks go to `<profile>/gallery-picks.json` (`pick_entry`:
  WGSL, program, knobs, c1–c5, background) for a future web showcase.

## State rules (most recurring bugs are copies drifting apart)

- One owner per fact; derive the rest. A cache stores the key it was built
  from and checks it on use. Audit and refactor order:
  `.private/dev-notes/STATE-AUDIT-2026-11-18.md`.
- One function per transition: the editor target changes only via
  `retarget_theme_editor`, drafts end via `settle_pane_draft` /
  `discard_theme_editor_session`. Don't set those fields elsewhere.
- egui temp data is for widget drafts. If it snapshots app data (Quick
  adjust's `GroupState`), store what it belongs to and re-check each frame.
- `normalize` must never drop user data (bundles/shaders were truncated at
  64): refuse when saving instead.
- State-bug tests drive the real UI across frames and transitions (switch
  pane, apply bundle, switch back): `color_adjust::tests::Frames` clicks
  widgets by rects recorded in test builds (`color_adjust::probe`).
- egui gathers `monitor_size` with the previous frame's zoom and applies a
  new zoom after: use the gather zoom (`ui_scale.rs`), or Auto UI size loops.
- Panes draw the shader instead of the gradient; the theme editor's
  "Shader background" switch stashes it in `effects.shaderBackgroundOff`.
- **Look state (themes, shaders, fonts, backing, Calm, chrome colors):
  read `docs/dev/LOOK-STATE.md` before changing any of it.** It lists where
  each fact lives, how a pane's look is resolved, and what every button
  changes. Rules in short:
  - Every look change goes through `change_look(LookChange, LookSource)`
    (`src/app/apply_look.rs`: Theme {WholeApp, AllTerminals, Pane},
    UseShared, Bundle, Shuffle, Preset). Buttons, bundles, Shuffle and Look
    presets all use it; the API and plugins will too. Never write
    `theme_id`, `*_theme_id`, `theme_overrides` or `pane_fonts` from new
    code. `apply_theme_sources_with` takes the Apply-to scopes as an
    argument: never swap `preferences.theme_apply` around a call.
  - `change_look` settles the editor first; the look history
    (`look_history.rs`) records it and Look → Undo look change reverts it.
  - Themes never change Calm; Apply leaves it alone. Calm, Look presets
    and the switches themselves are the user's controls for it.
  - Labels name the edit target (`edit_target_theme`), not the shared theme.
  - Add any new action to `look_actions::LookAction` (the table test then
    needs its effect) and update the doc's tables.
  - Profile files are copied to `~/.buttonscli-native/debug/backups/` before
    they are replaced (`src/storage/backups.rs`); loading never truncates
    lists (`normalize` keeps everything; caps only limit what the UI adds).

## Pane and input rules

- Tab indices change on move/close; PTY IDs are stable. Key fonts, themes and membership
  by ID. Remap indices together; never respawn a shell to switch tabs or themes.
- `visible_panes` is the requested group; `rendered_panes` is what fits on screen.
  Clicking an offscreen tab replaces the focused displayed slot (swap if already in
  the requested group). Clicking a displayed tab only focuses it. Counts preserve order.
- Pane numbers describe displayed slots, not `termN` identities. Tab/pane indicators
  use one `PANE_COLORS` entry per slot (theme accents when `pane_colors_distinct` is off);
  the hover label uses that terminal's theme and font preference.
- ChatGPT connections store `chatgpt:<reference>` in `credential_ref`; `provider_key`
  turns it into a fresh token. Never save those tokens as a plain API key.
  `chatgpt_plan` providers hide URL/format/key fields; that endpoint rejects
  non-streaming requests, so probes must stream. `ProviderSettings::normalize`
  must keep `chatgpt:native:v1:<hex>`; use `chatgpt::saved_key` in key loaders.
- The theme/shader editor targets `theme_editor.pane` (a PTY ID) in pane mode:
  the preview overlay shows only on that pane, and saving sets only that
  pane's `theme_overrides`, never shared sources.
  Edits never block: `autosave_theme_draft` keeps them when switching panes,
  on Keep and close, and on quit, in one reused file per pane marked
  `metadata.editOf` (`ThemeDefinition::is_edit()`). Only the Save buttons
  (`save_theme`, `src/app/theme_edits.rs`) write a real theme. Every new list
  of themes must skip `is_edit()`; built-ins must never set `editOf`.
  Rules: "Themes and kept edits" in `docs/dev/LOOK-STATE.md`.
- Drawing an editor page must not change the draft (a missing field is not
  `null`): any difference shows as "unsaved changes" and is written on close.
- Theme bundles and `pane_looks` are keyed by slot (`slot_order`: displayed
  panes, then other tabs), never by PTY ID. `preferences_to_save` fills
  `pane_looks`; unused slots wait in `pending_pane_looks` for new tabs.
- Never put terminal cells in an outer egui `ScrollArea`: backend scrolling, selection
  and PTY sizing already handle this. Dividers need their selection dead zone.
- Text backing: `src/app/text_backing.rs`, global `Preferences::text_backing`;
  renderer `vendor/egui_term/src/text_backing.rs`. Paint once after background
  callbacks, before all cell backgrounds/glyphs (per-cell feathering covers neighbors).
  Keep it out of theme import scopes. Experimental `available` is the kill switch.
  Custom colors: `TextBacking::colors/style/ring_width` (all panes) and a theme's
  `theme.terminal.textBacking` (`TextBackingColors`, wins per pane); rendered by
  `egui_term::BackingPalette` (Rings: outer ring first for all runs, then the core).
  Rings are hollow bands between `ring_stops` (distance, color); below full
  opacity overlapping rows show through each other (the user likes it, keep
  it); options live in
  `theme::RingOptions` (`rings` in theme JSON and settings) → `egui_term::RingStyle`.
  Flow needs the repaint request beside `backing_palette`.
  `RingOptions::letters` uses `egui_term/src/letter_rings.rs` instead: glyphs
  stamped from egui's font atlas into a mask, a chamfer distance map (capped
  at 0.9 MP, rebuilt only when the text on screen changes), colored through
  `ring_stops` and drawn as one texture.
  Inversion backs runs with their foreground (whole rows use the color of
  the row's first visible character), uses background for ink, ignores custom
  backing palettes while on, and preserves explicit TUI/selection/search colors.
  Web backing lives in `shader-playground/text-backing.js`; layout switches must
  preserve `backing-*` classes. Deploy the JS module along with app.js.
- Terminal content has a 4 pt horizontal/2 pt vertical inset; pane borders and hover
  geometry use the outer rectangle. Let the widget handle cell/input coordinates.
- The adapter locks arrows/Tab/Escape to the terminal. Repeated `request_focus` resets
  egui's event filter; preserve it, including while another native window is foreground.
  F6 intentionally transfers focus to workspace controls.
- Detached **ButtonsCLI Settings** must leave terminal input enabled. Embedded Settings
  and actual modal dialogs block it. Match that full title in window probes.
- Reclaim ordinary control focus, but preserve active TextEdit/F6 ownership. Clear
  popup and IME state on focus loss, including loss/regain batched in one frame.
- PTY replies/focus reports bypass user-input capture and scrolling. Invalidate the
  cached grid snapshot for every local grid/selection/search mutation.
- Mouse mode (`TermMode::MOUSE_MODE`): wheel sends buttons 64/65 (`wheel_reports`),
  Shift scrolls locally, like Alacritty. Only alt screen without mouse mode sends
  arrow keys. `sync` turns mouse reporting off if the shell echoes our last click
  report (stale mode from an exited/disconnected TUI); the pane menu has
  "Reset mouse mode". Pastes are sanitized (`sanitize_paste`, par-term's rule).
- Toolbar menus (status bar, tab strip, dock ⋮) use `ui.solo_menu_button`
  (`src/ui_text.rs`): egui 0.31 `menu_button`s in one `Ui` share menubar
  state, so hovering a sibling opened it. Keep `spaced_menu_button` for the
  top File/View menus and for submenus (it detects menu context; solo can't).
  **Never put a popup in a menu** (`ComboBox`, `color_edit_button_*`): a menu
  closes on a press outside its own rectangle, so popup items outside it do
  nothing. Use `ui_text::drop_down` and an inline `color_picker_color32`. A
  `ScrollArea` in a menu needs `min_scrolled_height`, or it stays at egui's
  first guess and hides entries. A right-click on a pane opens two menus
  (`src/app/pane_menu.rs`): egui knows only the full one, so presses on the
  small one are kept from `context_click_interaction`. Drive menus with `src/app/menu_tests.rs`.
  egui's menu `inner` is only `Some` on the closing frame: tests record
  what the contents drew instead.
- UI size is `ctx.set_zoom_factor` (`src/app/ui_scale.rs`, 0 = Auto from
  `monitor_size × zoom_factor`); egui's Ctrl +/- zoom is off. A zoom of
  0.8 on a 125% monitor reproduces 100% scaling (ppp 1.0) for visual checks.
  Detached viewports must not pass `with_position`/`with_inner_size` every
  frame (egui re-sends them as commands and fights drags).
- Fonts get a per-face `FontTweak::y_offset_factor` (`fonts::centered`) that
  centers capitals; `GLYPH_FALLBACKS` faces are never tweaked. Terminal cell
  height is `row_height.ceil()` (`egui_term` `font_measure`).
- Menu Paste sends `ViewportCommand::RequestPaste`; `deliver_menu_paste` takes the
  next frame's `Event::Paste` for that PTY ID before widgets see it.

## Themes and profiles

- Theme/shader/bundle authoring: `docs/dev/AUTHORING-THEME-BUNDLES.md`.
  File versions and checks for outside theme/bundle files:
  `src/look_format.rs` ("File versions" in `docs/dev/LOOK-STATE.md`).
  Deserialize a bundle only after `look_format::upgrade_bundle`.
  Pane Focus assets regenerate with `python scripts/generate-pane-focus-library.py`.
  The default looks (`everyday-*`) regenerate with
  `python scripts/generate-everyday-library.py`; edit the script, not the JSON.
  Theme sets (Quiet Hours, Cozy Seasons) come in with
  `python scripts/import-theme-set.py`; Library folders are decided by
  `src/theme_topics.rs`. Lists of shaders or bundles use
  `library_folders::FolderList`.
  Bundles queue at most eight looks (no cycling); applying one preserves the
  global shader-enable/Calm/font settings. Include static gradient fallbacks.

- `build.rs` embeds every `assets/themes/*.json`; **rebuild after asset edits**.
  The AI theme guide is `assets/prompts/themeprompts.md` (`include_str!`).
  `assets/generated/legacy-code-themes.json` supplies the generated legacy catalog.
- Runtime personal themes: `~/.buttonscli-native/profiles/<profile>/themes/`.
  Native settings stay in `~/.buttonscli-native/`; `~/.buttonscli/` is read-only import input.
  Tests must use owned temporary profiles, never the user's normal profile.
- App, terminal, fonts, gradient and effects have independent source IDs. Preserve
  `theme_apply` scopes, per-PTY overrides, Calm mode and unsupported JSON fields.
- Editor state lives in `theme_editor.session` (`source_id`, draft, original,
  file, preview); open a new one with `EditorSession::new`, after saving or
  settling the old draft. **Save changes** updates the theme, **Save as new theme** makes one. Library/Edit/Generate
  use ordinary page scrolling, with separate positions, not stacked resize panels.
- Theme shader strings are inert metadata. Do not claim legacy GLSL effects execute.
- Custom shader code gets `strength`, `bg` and c1–c5; `CustomShader::y_up` (default on)
  flips p.y for code only, never presets. Code that uses `strength` is not faded by the
  host. The uniform is 144 bytes: base, c1–c3, knobs, c4, c5 (GPU tests build it by
  hand). `ShaderBackground::theme_colors` keeps the shader's own colors while unused.
  Shader AI prompts must keep the Style notes (`shader_ai::settings_text`).
- Built-in shaders/bundles: `assets/library/*.json` (`src/library.rs`), filled by
  Settings → Release picks (`src/app/release_picks.rs`). Copied themes carry
  `metadata.releasePickFrom`; only that marker allows overwriting a file.
  Whole-profile export: `BUTTONSCLI_EXPORT_ACTIVE_PROFILE=1 cargo test --locked
  --lib export_active_profile_into_this_checkout -- --ignored` (reads profile only).
  Add `BUTTONSCLI_EXPORT_BUNDLES="a,b"` to copy only those bundles and their themes.
  Bundles carry `row_banding_brightness` (absent = keep current).
- Terminal shader/gradient time is `motion_time` (real time × `motion_speed`,
  summed per frame so speed changes never jump); speed 0 holds the frame and
  stops repaint requests. Look presets and status-bar Motion/Look: `src/app/looks.rs`.
  Look → Override panes (`strength_override`) is presentation only:
  `apply_live_switches` (`src/app/pane_look.rs`, with Calm and classic
  effects) for every pane; never write it into themes.
- A pane's look is decided only by `resolve_pane_look(pty)`
  (`src/app/pane_look.rs`: origin, presentation, font and why);
  `settled_presentation_for`, `font_for_pane` (`resolve_pane_font`),
  `theme_for_tab` and `terminal_presentation` agree with it. Settings →
  Debug shows "Why does this pane look like this?" and Copy look as JSON
  (`look_report`).
  Status-bar shader edits (`edit_pane_look`) leave the editor in pane mode,
  so results skip the app colors; `look_target_hint`/`use_look_everywhere`
  is the way out. Shared panes use `terminal_presentation()` directly in
  the pane loop, so per-pane effects (the Shuffle fade) must add them to
  `override_themes`.
  Shuffle (Look menu): `src/app/shuffle.rs`. Its fade goes through
  `app_theme_colors()` and `terminal_presentation_for` (which wraps
  `settled_presentation_for`); read colors through those, not
  `active_app_theme().colors`, or chrome jumps mid-fade.
- Shader/effect time goes through `animation_clock` (stepped to the app-wide
  `animation_fps`, 1–240); repaint requests alone don't cap FPS. Panes use
  the motion clock: `advance_motion_clock` ticks on real time (fixed steps,
  `ANIMATION_TICK_SLACK`), Motion only scales each step; never step
  `motion_time` itself (that made Motion lower the frame rate). Repaint with
  `animation_delay(now)` (time to the next tick), not a fixed interval
  after the frame. `animation_match_display` is read-only migration.
  FPS is never part of a theme: keep it out of `NATIVE_APPEARANCE_FIELDS`
  (theme copies used to reset it on apply). Use
  `effective_animation_fps()` for repaint pacing: it lowers FPS only while
  minimized (`power_saving`; an unfocused visible window keeps full rate, egui
  0.31 has no occlusion flag); output repaints are capped via
  `egui_term::set_output_repaint_interval`. Menu/status-bar
  shader controls use `edit_pane_look` (the "Edit for: Pane N" draft).
  Changing another pane's theme must call `settle_pane_draft` (autosave):
  `clear_theme_preview` only takes the overlay off and leaves the edit unsaved.
- egui buttons paint `weak_bg_fill`: theme hover/active colors must set both
  `bg_fill` and `weak_bg_fill`, or hover stays egui's stock grey.
  `SIMPLE_NOISE_HIDDEN` hides and disables simple noise for now.
- UI tests must not hard-code positions or theme names that depend on the
  built-in catalog/library size or status-bar width; find text in a settled frame.
  Release picks can add "<name> vN" built-ins: compute expected copy names
  with `next_theme_version` over `themes.all()` before saving.
- Live switches (`LIVE_SWITCHES`: Calm, shaders on, advanced effects, focused
  pane only) and `classic_effects` are never applied from a theme's
  `nativeAppearance`; `without_classic_effects` strips static, scanlines and
  gradient motion in both presentation paths. Keep new global switches out of
  `NATIVE_APPEARANCE_FIELDS`.
- Panel backgrounds (`src/app/panel_background.rs`, Settings → Experimental):
  a panel calls `reserve(ui)` right after its shade and
  `fill_panel_background` after `.show()`, when its final size is known. Kept
  out of themes, bundles and look history on purpose.
- Foldable Settings sections: `folding_section` + `section_open` /
  `toggle_section` (`settings_layout.folded`). The body does not run while
  folded, so side effects (taking a worker result) must not live only there.
- Left-panel folder buttons (`src/app/dock_nav.rs`, Settings → Experimental)
  read the screen via `TerminalBackend::screen_rows`, never the disk. Test
  with a long listing: the `ls` line scrolls off screen. In-terminal folder
  buttons (`src/app/folder_chips.rs`, `DockNavigation::in_terminal`) reuse
  that parser; spans are cached per pane by output sequence/scroll/size.
  A listing's output ends at the next row that starts with the same prompt
  text (`dock_nav::newest_listing`), so later output never adds folders.
- Left panel entries are `CommandPreset`s with a `kind` (Command, Separator,
  Spacer), `tint` and `wide` (`src/app/dock_style.rs`). Separators and
  gaps never run and are left out of the control API's preset list.
  `with_tint` swaps the visuals and restores them; a `ui.scope` would make
  a child `Ui` and break the dock's wrapping rows. AI Help adds entries
  through `AiHelpCommand::AddToDock` (`CodeKind::dock_entries`).
- Left-panel buttons are drawn by `dock_button` and laid out by
  `dock_button_rows` (`src/app/dock_style.rs`), also for folder navigation.
  Never use `ui.horizontal` for a row of buttons taller than
  `interact_size.y` (18): it re-centers on each taller widget, so every
  button sits lower than the one before. Fix the row height first.
  A label must be truncated, never wider than its row: one overflow widens the
  panel and cuts off everything below. In layout tests `set_max_width` can't
  shrink a `CentralPanel`; use a `scope_builder` with a `max_rect`.
- Shell integration (OSC 133/633): vte ignores these, so
  `session::marks::MarkScanner` finds them in `OutputCapture`'s raw observer
  and keeps a `CommandLog` (exit codes, absolute output positions). Scripts:
  `assets/shell-integration/`, injected by `src/shell_integration.rs` only
  for shells started without their own args (PowerShell inline via
  `-EncodedCommand`; bash `--rcfile`; zsh `ZDOTDIR`; fish
  `--init-command`). `BackendSettings::env` carries extra env. ConPTY passes
  the marks through: `powershell_integration_reports_exit_codes` (ignored
  probe) checks it. A D mark without a C mark is not a command (empty Enter).
  Alerts/badges: `src/app/command_alerts.rs`.
- The shader window is a deferred viewport (own clock via `advance_clock`,
  state in an `Arc<Mutex>` in ctx data): an immediate viewport only redraws
  when the main window does, which ran it at a few FPS.
- OSC 52 copy arrives as `PtyEvent::ClipboardStore` in
  `process_terminal_events` (`program_clipboard`); reads stay denied.
- Python edit scripts: pass `encoding='utf-8'` (the default here is cp1252).
- Python edit scripts: write them with the Write tool and run the file; Bash
  heredocs mangle `\n` inside Python strings here. GNU sed/perl one-liners
  also turn `\x1b` into a raw ESC byte; check with `grep -c $'\x1b' file`.
- Look → Test text (`src/test_text.rs`, `src/app/test_text.rs`) is a virtual
  tab with profile ID `buttonscli-test-text`; `open_tab_in` recreates it, so
  reopen-closed and tab groups work without a shell.
- Isolated app runs (USERPROFILE scratch): the first run shows a language/look
  dialog, and its look sets `preferences.pane_looks`, which override
  `theme_id`. Stop only the PID you started; never stop every `buttonscli`.

- App icon: `packaging/icon.png` (1024, Linux/macOS packages), `icon.ico`
  (embedded in the Windows exe by `build.rs` via `winresource`, with the
  build version) and `icon-256.png` (`buttonscli::app_icon()`, every native
  viewport; detached viewports don't inherit it). Source art is in
  `.private/icons/` (gitignored): never `include_bytes!` from there.

- Microsoft Store package (MSIX): `docs/dev/WINDOWS-STORE.md`. `msix::is_packaged()`
  is the one check; in a package never hand out `current_exe()` paths (use
  `msix::alias`). The *MSIX package* workflow installs and starts it on Windows.
- Bundled fonts: add the license to `assets/fonts/NOTICE.md` and
  `packaging/font-licenses.sh`. To drop a font, map its name in
  `fonts::current_family_name` so old themes and settings still load.
- One-line installers: `packaging/install/install.{sh,ps1,cmd}`, served at
  `https://buttonscli.com/install.*` (copy them to the amp web root after edits).
  They resolve the version from the `releases/latest` redirect and depend on the
  release asset names in `release.yml`: rename assets only together. Linux test
  harness (disposable podman, six distros + a real window check):
  `/home/tom/isolated-apps/tests/buttonscli-installer/{run,gui}.sh` in FedoraDesktop
  WSL; run via `wsl.exe -d FedoraDesktop -u tom --exec sh …` from PowerShell
  (Git Bash rewrites the path). wuu73.org/vibe's `vibes.ps1` and
  `vibes-ubuntu-v2.sh` offer ButtonsCLI as a menu item that calls them.
- Translations: `python scripts/i18n-work.py status|next|apply`
  (`docs/dev/TRANSLATIONS.md`). Batches land in `src/i18n/overlay.json`
  (partial locales allowed, wins over the catalogs); never hand-edit the
  full catalogs for that. One agent per locale writing only scratch files;
  you run `apply`.
  UI audit regression fixtures: `python scripts/test_audit_i18n.py`. The audit
  follows widget text arguments across lines; mark English variable/table sources
  with `crate::i18n::key("…")` before translating at the display site. Never mark
  user names or IDs. `MessageKey` English (`fn english` in `i18n.rs`) also
  goes through `literal`; the audit collects it. In egui 0.31, use `ComboBox::new("stable English ID",
  translated_label)` for a translated labeled picker: neither `.id_salt()` nor
  `.label()` exists on that builder. Collapsing headers use `.id_salt()`.
- **WASM build is paused**: the CI `web` job has `if: ${{ false }}` and
  `web/web-config.json` has `"enabled": false`. Flip both to resume.
- Browser showcase: `src/web_showcase.rs`, `web/web-config.json`, `web/README.md`.
- Agent control walkthrough page: `shader-playground/agents/` (scripted, all
  fake; `/native/try/agents/` once deployed with the playground). Preview with
  the `shader-playground` entry in `.claude/launch.json`, then `/agents/`.
- Standalone HTML/WebGPU playground: `shader-playground/` (independent of paused
  WASM). Refresh its public-only catalog with `python scripts/export-shader-playground.py`;
  serves on localhost/HTTPS. Native `shaderBackground` can be JSON null; exporters
  must handle it. WGSL uniform layout and custom strength behavior mirror native.
  Palette export must mirror `app::shader_palette`: explicit palettes can have
  only 3–4 colors; remaining slots inherit gradient/accent/ANSI colors. ANSI can
  be an object or array. Chrome colors use a bundle's `app_theme_id`.
  Production `/native/try/` is the standalone playground now, not WASM. Homepage
  generator is mirrored in `site-src/`; its `#playground` uses `embed.js`. Keep
  old WASM archives outside the public root; do not redeploy `web/pkg/` there.
  WASM uses WGPU/WebGPU and the shared shader renderer. Eframe 0.31 needs
  a direct `egui-wgpu` fragile-send-sync feature and direct Naga for WGSL checks. Config visibility changes
  need a reload only; Rust changes need `scripts/build-web.ps1` to refresh pkg/ and
  its build receipt. `web/showcase-library.json` is an optional gitignored personal
  library export. Never publish native.json or provider settings as web assets.
- Profile packs: `scripts/generate-showcase-bundles.py` +
  `scripts/install-showcase-profile.py`; close the app before merging native.json,
  or its in-memory preferences can overwrite additions. Personal theme references
  must be `personal:<profile>:<filename-stem>`, not just metadata.id.

## Validation and traps

```text
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown --no-default-features -- -D warnings
cargo build --locked --release --bin buttonscli
```

- Use pinned egui/eframe 0.31 APIs; current upstream docs may describe incompatible APIs.
- Performance: `show_viewport_immediate` couples parent/child redraws in egui 0.31.
  Offscreen shader previews need `ui.is_rect_visible(rect)` before callback creation
  and animation scheduling: paint clipping does not skip wgpu callback preparation.
  Research/next steps: `.private/dev-notes/codex-optimize-ideas.md` (2026-11-16;
  source audit, not measured performance). Keep worker polling outside culling guards.
- Linux CPU/RAM: `python3 scripts/measure-linux.py BINARY --panes 1 4 [--output CMD]
  [--theme ID] [--focus]` (own Xvfb and profile; CPU, FPS, wakeups, RAM). Build with
  `CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none`; a settled
  prompt must show 0 FPS. The first ~10 s include the fading start message.
- `request_repaint()` makes egui draw **two** frames, and `request_repaint_after(d)`
  wakes 1/60 s early. Use a non-zero delay for one-shot redraws and
  `exact_repaint_delay` for animation ticks.
- Without a GPU, `vendor/egui-wgpu` redraws only changed regions
  (`BUTTONSCLI.md` there; `BUTTONSCLI_FULL_REDRAW=1` compares). A paint callback
  must return a `picture_key` covering everything it draws, or `None`.
- Windows draws with Vulkan first and falls back to DirectX 12 (`src/main.rs`,
  `wgpu` feature `dx12`). GitHub's Windows runners have only DirectX 12.
- Installed fonts are mapped, never read whole or given to egui as owned data
  (egui copies those).
- Use `wrapping_row` for button rows: egui's centered `horizontal_wrapped` can make
  successive controls descend with larger fonts. Rows mixing labels, small and full
  buttons (status bar) use `centered_wrapping_row` (fixed line height, centered). Favorites allocate the name/star
  together before wrapping; `push_id` alone does not keep a pair together.
- `ComboBox::width` is a minimum. Long selected labels can expand a wrapping row
  even with `truncate()`; use a nonwrapping label/picker row with the remaining width.
- CI uses newer stable Rust than some local installs. Write explicit `f32` literals
  for `Stroke::new` widths; Rust 1.97 rejects float fallback under strict Clippy.
  Pass Copy closures directly to generic helpers (`is_some_and(shows)`, without
  `&shows`); newer Clippy rejects that needless borrow in screenshot helpers.
- Explicit Windows probes: `cargo test --locked --lib <name> -- --ignored --test-threads=1`.
  Useful names: `tab_clicks_replace_focused_pane_and_keep_keyboard_input`,
  `three_panes_select_copy_scroll_and_route_keyboard_independently`,
  `terminal_keys_do_not_navigate_or_activate_workspace_controls`,
  `native_clipboard_and_detached_settings_probe`.
  Idle return/latency: `native_keyboard_recovers_after_idle_window_switches`;
  adapter lock checks: `cargo test --locked -p egui_term --lib input_recovery_tests
  -- --include-ignored --test-threads=1` (uses owned Windows shells).
- Visual look checks without touching the docs: `scripts/docs-capture.ps1 -Qa`
  (`QA_SHOTS` in `docs_capture.rs`; PNGs in `target/docs-capture/qa/`). It
  caught a pane-only editor preview that was never drawn. egui shows no
  tooltips for the probe's synthetic pointer.
- Docs screenshots: `scripts/docs-capture.ps1 [-Only a,b] [-DryRun]` runs the
  ignored `native_docs_capture` probe (`src/app/docs_capture.rs`, guide in
  `docs/dev/DOCS-SCREENSHOTS.md`). Crops use named anchors
  (`docs_capture::anchor`); a new `<!-- IMAGE: -->` marker needs a shot or a
  `MANUAL` entry, or `shot_list_matches_image_markers` fails. It clears egui
  memory per shot, so anything a probe puts in ctx data (the shader format)
  must be put back. Simulated tabs ask a real provider on their first tick,
  with the keychain entry of profile `default`: probes set
  `tab.simulated = None`. `ViewportCommand::InnerSize` is in points at the
  current zoom, so set pixels-per-point first.
- Terminal key and mouse tests live in the widget: `cargo test --locked -p egui_term
  --lib` (plain `cargo test` skips them).
- Enter in a singleline `TextEdit` drops its focus in egui 0.31: test
  `lost_focus() && key_pressed(Enter)`, never `has_focus()`.
- Type-check Windows code from Linux: `apt install gcc-mingw-w64-x86-64`, `rustup
  target add x86_64-pc-windows-gnu`, then `cargo check --locked --target
  x86_64-pc-windows-gnu` with its own `CARGO_TARGET_DIR`.
- `scripts/native-smoke.ps1 -SkipBuild -Release` checks isolated startup, not interactive
  acceptance. Do not rebuild a running test executable; Windows locks it.
- Xvfb checks: `xdotool click` presses and releases inside one frame, which
  sliders and open egui menus ignore. Use mousedown, a short sleep, mouseup.
- Real-mouse checks: Win32 `SendInput`/`mouse_event` drags against the isolated
  debug exe, then `Get-Clipboard`. Screenshot first: a miss on the dock looks
  like a failed copy.
- Quick visual check: run `target/debug/buttonscli.exe` with `USERPROFILE`/`HOME` set
  to a scratch folder (isolated profile), then capture it with Win32 `PrintWindow`
  after `SetProcessDPIAware` (otherwise 150% scaling crops it). Computer-use cannot
  target the uninstalled exe. Stop only that debug process afterwards.
- Existing incremental-cache/PDB-collision warnings are nonfatal. Fix actual errors;
  do not delete broad caches. `--lib` avoids the test binary/library output collision.
- Agent control client: `src/ctl/` (lib `buttonscli::ctl`), shipped as the console
  bin `buttonsclictl` (`ctl`/`mcp`) and as `buttonscli ctl|mcp`. The release app is a
  Windows GUI exe, so it only prints into pipes. Keep `scripts/*.mjs` (legacy Node)
  behavior in sync until they are removed; `node scripts/test-mcp-sdk.mjs --server
  target/debug/buttonsclictl.exe [--descriptor <live file>]` runs the official MCP
  client against the Rust server. Send integer JSON (`client::number`): the API
  rejects `120.0`.
- AI shader prompt = `assets/prompts/shader-guide.md` (`include_str!`; tests compile
  and, with a GPU, draw every example: `guide_examples_draw_and_bad_pictures_are_named`
  with `BUTTONSCLI_SHADER_GUIDE_DIR` saves PNGs). `p.y` is -0.5..0.5 at Scale 1.
  A new helper needs four places: `shader_helpers.wgsl`, `HELPER_NAMES`/`HELPER_COSTS`,
  the guide and `docs/guide/shader-code.md`. Helpers may loop freely; custom code
  only in fixed-count `for` loops (`loop_trips`).
  wgpu error scopes are per device: build custom pipelines via `checked_pipeline`.
- Shader options (`Preferences::shader_lab`, UI in `power.rs::shader_options`,
  shown under Create with AI → Options for everyone): judge mode (default
  FixOnly), picture check, loops (default on), work limit, `design_theme`.
  Feedback is also an ordinary opt-in option there; `shader_lab()` must not mask
  it behind debug tools. Debug/Gallery and Release picks remain developer-only.
  Rules reach the checker through the global `shader_expression::set_rules`;
  tests must call `function_with(custom, rules)` so parallel tests do not share
  it. The check cache key is `(source, loops, cost_limit, feedback)`: a new rule
  field must join it. Loops are proven finite by `loop_trips` (text shape)
  matched against Naga `Loop` statements in order; keep both in step. A refusal
  must say its own cause: models repair from the message. Built-in library
  shaders use loops, so `library` tests fail if the default turns them off.
- Feedback (`prev(q)`): `uses_feedback` detects calls; the checker adds
  `PREV_STUB`, `combine` adds `PREV_FRAME` (bindings 1/2). Such shaders draw into
  two `Rgba16Float` frames per pane (8-bit never fades to zero) via
  `FeedbackPane::advance` in `prepare` (egui's encoder runs before the main
  pass), then `show` copies to the screen in `paint`. A frame is drawn only when
  shader time changes (`drawn_at`): repaints are ~2x the animation FPS. Keep
  the feedback guide text in `shader_ai::FEEDBACK`, not the guide file (its
  examples compile without feedback).
- Shader frames (`FeedbackPane`) live in ctx data (`frames(ctx)`), not in
  `Resources`, so `release_unused_frames` can free them when no shader draws.
  Besides `prev()` shaders, every shader uses one (single, no `prev`) when
  `set_detail` is below 1. The colors' `.w` parts are not spare: `base.w` is
  the dither switch, c1–c4 carry `mouse()`, `typing()`, `output()` (`EVENTS`).
- Text trails (`src/plugins/effects/text_trails.rs`, `Preferences::text_trails`):
  `TerminalView::set_text_layer` hands over the frame's glyphs; only glyphs
  that left are stamped, using egui's atlas (`egui_wgpu::FontAtlas`, our
  patch). A still screen must return no callback, or idle panes keep drawing.
- GPU tests run on Linux with lavapipe (no GPU needed): `XDG_RUNTIME_DIR=/tmp
  cargo test --locked --lib native_adapter -- --ignored`. Pictures of built-in
  shaders: `draw_library_shaders` with `BUTTONSCLI_SHADER_GALLERY_DIR` and
  optional `BUTTONSCLI_SHADER_GALLERY_NAMES="a,b"`.
- Theme + shader (`shader_ai::ThemeRequest`, `theme_part`): parse only the
  `<theme>` tag (the shader's braces confuse `extract_json_object`), with the
  editor draft as base; `theme_generation::schema_text` is shared with the
  Generate tab. Gated by `theme_generation_available()`, not shader access.
- Vault pastes by agents: `src/app/secret_api.rs` (prompt), queue
  `src/session/secrets.rs`, masking `src/session/secret_mask.rs`. Terminal text
  that leaves the app must come from `OutputCapture`'s read functions (they mask
  whole secrets before cutting; never slice `tail` yourself) or go through
  `mask_text`. Never mask partial matches: that lets a caller guess a secret one
  character at a time. A text field in a window drawn before the panes must
  consume Enter, or the terminal gets it too.
- Provider endpoints: `validate_endpoint` allows plain HTTP only for loopback,
  private addresses and local names. Every request path calls it.
- AI shader generation: `src/shader_ai.rs`; workers/editor: `src/app.rs`.
  Shared admission checks: `src/plugins/effects/shader_expression.rs`; GPU calls:
  `shader_background.rs`. `scripts/theme-eval.py` evaluates palettes, not shaders.
- All implemented catalog features are active/free without flags or account grants.
  Agent Mode also checks `ai_agent_available()` separately: keep it available by
  default. GuidedOnboarding and the absent legacy ShaderLab are planned placeholders.
  Verify production defaults in isolation (app tests otherwise install global flags):
  `cargo test --locked --release --lib public_features_work_without_local_flags --
  --ignored --test-threads=1`.
  Ordinary AI Help uses your own provider; Agent Mode is an explicit execution choice.
  Chat UI/routing: `src/app/ai_help.rs`; tests: `src/app/ai_help_tests.rs`.
  Paste buttons and left panel entries both come from `code_kind`
  (`src/app/ai_help_code.rs`) on the answer's code blocks. Never depend on the
  model's `<commands>` tag for commands: most models skip it. Layout shots on
  Linux too: `native_ai_help_chat_layout_probe` under `xvfb-run`
  (`BUTTONSCLI_AI_HELP_CAPTURE_DIR`).
  `selected_target` is for the next question; `target` pins existing suggestions. Never
  fall back to the focused tab for queued requests, previews or delivery. Preview workers
  must match `context_generation` before publishing. Keep keys in OS credentials.
  See `docs/dev/LOCAL-FEATURE-FLAGS.md` for gated-feature testing.
- `vendor/alacritty_terminal` tests cannot run here (not a workspace member, dev-deps):
  put tests for fork changes in `egui_term` (it calls `selection_to_string` etc.).
- Text from the terminal or a file name that ends up in a typed command goes
  through `dock_nav::cd_command`'s rules: cmd does not treat single quotes as
  quotes, and PowerShell ends strings at curly quotes. No safe form: no button.
- Known holes in dependencies: `cargo audit` (compatible updates: `cargo update -p`).
- Cargo Git installation can retain local vendor patches; crates.io publication cannot
  use path-only dependencies. See `docs/dev/CARGO-INSTALL.md`. Do not replace forks with upstream
  releases merely to make packaging pass.
- A Windows pass does not certify Linux/macOS interaction or a multi-hour soak.
- Help mode and the first-run tour: `src/app/help_mode.rs`, all texts in
  `src/app/help_topics.rs`, tests in `help_tests.rs`. The `ui_text` helpers
  (`spaced_button`, `solo_menu_button`…) note every control by its English
  label (`src/ui_help.rs`), so most only need a topic. Controls drawn with
  `ui.add(…)` or with a shared label ("+") call `.help_topic("id")`; a block of
  sliders goes in `ui_help::region`. Clicks are dropped in
  `filter_help_input` (`raw_input_hook`), main window only.
- xdotool checks: `windowfocus` the window first (no window manager), and move
  the mouse in several small steps: after one click, egui shows no tooltips
  for a pointer that jumps, because it never sees it move.
- Release check: `src/update_check.rs` (one GitHub `releases/latest` request
  at startup, `check_for_updates`, `BUTTONSCLI_NO_UPDATE_CHECK=1`) and the
  status bar link in `src/app/updates.rs`. Tests never call `spawn` (smoke runs set the env var); feed
  `update_rx` by hand. Not an updater: `src/distribution.rs` is the future
  signed one.
- Signed developer notices: `src/announcements.rs` (bounded Ed25519 envelope),
  `src/app/announcements.rs` (UI); maintainer flow `docs/dev/SIGNED-NOTICES.md`.
  `assets/announcement-keys.json` embeds public keys only; never regenerate those
  identities casually or put private keys in Git/on AMP. `announcement-tool`
  requires `--features release-tools`. Feed `app-notices/messages.json.txt` is
  inactive until renamed to `.json`; every edit needs a new signature and higher
  sequence. Tests inject feeds; never enable network checks in tests.
- Feedback and AI reports: form `src/app/feedback_form.rs`, request
  `src/feedback.rs`, receiver `feedback-server/` (container on amp, its README
  has the deploy steps). All three follow
  `tests/fixtures/feedback-contract.json`. A new place that shows AI text needs
  a **Report** button (`FeedbackForm::report_ai`): the Microsoft Store requires
  it. Update `docs/PRIVACY-AND-FEEDBACK.md` when anything more is sent.
- `self.notice` messages render as a fading overlay (`src/app/notices.rs`,
  `notice_seconds`), never a layout row: rows above terminals resize every PTY.
  Logs/crash reports: `src/diagnostics.rs` (`~/.buttonscli-native/logs`, local only);
  `RUST_LOG` overrides the default `warn,buttonscli=info` filter.
- Version logic: `scripts/release-version.sh next [auto|patch|minor|major]` (stdout:
  the version; stderr: why). Test it in a scratch `git init` copy, never by tagging
  this repo. Draft releases have no tag yet; it reads their `targetCommitish`.
- Agent Mode must probe the current interpreter: `SessionInfo.shell` describes
  the launcher and can be wrong after SSH/WSL. See `src/assistant/agent.rs` and
  `agent_pty_tests.rs`. Keep framing short enough for 24-column panes; ConPTY
  can use cursor positioning instead of CRLF. Wait for completion and a root UI
  pass before the next action; never fall back to the launch-shell dialect.
- Status sizing: the bar wraps (user's choice; never force one row), is capped at
  40% of the window with vertical scroll, ignores unusable minimize/restore sizes
  and repaints when its height changes (egui panels reuse last frame's height). `status_bar_tests.rs` covers cached heights, narrow
  windows, 1px transitions and fonts; `native_status_bar_resize_probe` captures QA.
- Website (amp, `ssh <AMP_HOST>` from PowerShell; Git Bash has no key; the repo is public, so keep the real host IP out of tracked files and set it locally):
  web root `/var/www/buttonscli.com/html`. `/docs/` is the Classic (Tauri)
  docs: never overwrite it. Live homepage = variant **d** (Hairline); Classic
  homepage at `/classic/`. Never hand-edit generated files on amp: change the
  repo, merge, then deploy from `main`. Site icon source:
  `.private/icons/codex-output/tom1.png` (black tile); the app icon uses
  `tom1-transp.png`. Sync both after doc/homepage changes merge:
  - **Docs** (`/native/docs/`, from `docs/guide/`). In PowerShell (Git Bash
    rewrites `/native/docs` into a Windows path), in `site/`:
    `$env:DOCS_SITE='https://buttonscli.com'; $env:DOCS_BASE='/native/docs';
    $env:DOCS_HIDE_PLACEHOLDERS='1'; npm run build`. Check `dist/index.html`
    links start `/native/docs/`. Then `tar -czf $env:TEMP\native-docs.tgz -C
    dist .`, scp it to `/tmp/`, and on amp extract into `html/native/docs-next`,
    `mv html/native/docs ~/backups/native-docs-<UTC stamp>`, rename
    `docs-next` to `docs`. Verify with curl (200s, new text, a
    `/de/theme-gallery/` image). Rollback: move the backup back.
  - **Homepage** (`site-src/`, generator copy lives in amp
    `/var/www/buttonscli.com/site-src/`). Back up that folder to
    `~/backups/site-src-<stamp>`, upload the changed `site-src` files from
    `main` (`build_new.py`, `activate.sh`, `make_sitemap.py`, `assets/`,
    `static/`; pipe `git show origin/main:<path>` over ssh and compare
    sha256), run `python3 build_new.py`, look at
    `https://buttonscli.com/new_abcd00/d/`, then `./activate.sh d` (backs up
    and prints the `rollback.sh <dir>` argument). It also installs
    `static/robots.txt`/`llms.txt` and rewrites the sitemap.
  - **Playground** (`/native/try/`, incl. `agents/`): `site-src/deploy-playground.py`
    (see `site-src/README.md`); it re-activates `--variant`, default `d`.
  - Local preview first: `site-src/README.md` (mirror assets and
    `shader-playground/` into `.private/site-preview/html/`).
