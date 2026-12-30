# Changelog

## Unreleased

- **Paste next to the mouse.** Right-clicking a terminal now opens two menus:
  the usual one, and a small one with **Paste** just left of the mouse.
- **176 new themes, each with its own shader**, in two Library sections:
  **Quiet Hours** (105 calm scenes: rain, storms, snow, seasons, shapes) and
  **Cozy Seasons** (71 for holidays and seasons). 13 new bundles use them.
- **Folders for themes, shaders and bundles**: Weather, Seasons, Holidays,
  Nature, Cozy, Shapes, Space, Retro, Neon and classic color schemes. Your own
  are sorted by name.
- Themes, shaders and bundles can be listed **newest first**.
- **Agents can paste vault secrets without seeing them.** Each secret in Quick
  Secrets has a handle such as `SECRET_GITHUB_F5A4BB6`. An agent (MCP,
  `buttonsclictl secret-paste`) names the handle, and you are asked before
  anything is pasted. What it does and does not protect is in
  `docs/CONTROL-API.md`.
- Fixed: agents and AI Help could read a vault secret back from terminal output
  after you pasted it. They now see its handle instead.
- **Shuffle button** in the status bar: one click fades to the next theme, the
  same as Look → Shuffle → Next. It uses the settings there.
- **New defaults.** Auto contrast is on at 15:1, text backing has the softest
  edges, panels have a soft light from the left with a little grain, and
  Shuffle fades in 1.5 seconds. Choices you already saved are kept.
- **Panel backgrounds.** Settings → Experimental
- **Report a bad AI answer.** AI Help and the chat window have **Report** on
  each answer, and the Help menu has it for themes, shaders and anything else.
  You see everything before it is sent, and your question is left out unless
  you tick it.
- **Send Feedback** is back in the Help menu, in its own window.
- Fixed (Linux, macOS): saving could fail with "another native instance is
  saving settings" when a shell started at the same moment.
- **Panel backgrounds (experiment, off by default).** Settings → Experimental
  can draw a gradient, a pattern (dots, grid, stripes, lattice, checks, waves)
  and grain behind the left panel and the bars. It is separate from themes and
  bundles, which stay as they are.
- Removed two bundled fonts: **Code New Roman** (its license does not clearly
  allow us to ship it) and **Serious Shanns**. Themes and settings that used
  them switch to JetBrains Mono and Recursive Mono Casual by themselves.
- Fixed: on Windows PCs without a Vulkan driver (virtual machines, some remote
  desktops) the app closed without showing a window. It now uses DirectX 12.
- Downloads now include the license texts of the bundled fonts.
- Preparation for the Microsoft Store: an MSIX package. That copy does not
  look for releases on GitHub, because the Store updates it.
- Fixed: **Terminal font** in a pane's right-click menu ignored clicks on some
  fonts, depending on where the menu stood. Shuffle's **From** list in the Look
  menu had the same fault. The lists now open inside the menu and stay open, so
  you can try several.
- Fixed: a pane's right-click menu hid its last entries (Shader, Terminal font)
  until you scrolled it.
- Fixed: the terminal could stop taking keys after a menu closed.
- Fixed: after right-click copied a selection, right-click never opened the menu
  again. Copying now clears the selection.
- Fixed: installed fonts could show in italic; upright is now preferred. Icon
  fonts without letters are no longer offered for terminals.
- **Classic effects** says when it changes nothing, because no theme on screen
  has static, scanlines or a moving gradient, or because Calm is on.
- **Everyday looks: ten calm themes**, from plain Charcoal and Linen to First
  Snow, Spring Rain, Autumn Leaves, Winter Village and Northern Lights. Buttons,
  bars and terminal colors are matched and checked for contrast, and nothing
  flashes. The **Minimal**, **Moderate** and **Showoff** looks now use them;
  your own themes and the older bundles are unchanged.
- **Tidier panels.** Compact left-panel buttons fill each row, the panel title
  no longer runs under its buttons, bars have a faint shade, lines follow the
  theme, status bar buttons are one size, and scrollbars stay quiet until you
  point at them. Shaders and gradients fill the whole pane.
- **Left-panel buttons line up again** and no longer crowd each other: every
  row is level, reaches both edges, and uses equal columns where the labels
  fit. The buttons also have a soft shadow and a faint top light, and stay
  visible on themes that gave them the panel's own color.
- Fixed: one left-panel button with a very long name widened the panel and cut
  off everything below it. Long names now end in "…" and show whole on hover.
- Light themes: buttons, disabled buttons and strong text are readable.
- Fixed: a bundle, Look preset or theme picked outside Settings left the
  previous theme's button colors on the menu, status bar and top buttons.
- Fixed: bold terminal text was drawn at 70% strength, and dim text was bold.
- **Small theme edits no longer fill your Library with copies.** Edits stay on
  the pane you changed, also after a restart, and the theme itself changes
  only when you save. There is one set of buttons everywhere: **Save changes**
  (updates the theme wherever it is used; bundles keep their look), **Save as
  new theme** and **Undo changes**. Your existing themes are not touched.
- **Tidier Theme Library.** Your own themes come first, and *Name*, *Name v2*,
  *Name v3* show as one theme with its versions behind a button. **Tidy up my
  themes** puts away old versions nothing uses; you can bring them back.
  Unsaved edits that nothing has used for 30 days are removed.
- The Edit page shows changes as you make them (new profiles), with the save
  buttons at the top and rarely used options folded.
- Editing the shared theme no longer drops right-click colors of the left
  panel and status bar, and switching profiles shows the new profile's own
  pane looks.
- **Text trails.** Text that scrolls away or is cleared can fade out slowly
  behind the live text: **◐ Look → Text trails** has Fade, Smoke, Trippy and
  Drip, with a length and a strength. Off by default; nothing is drawn while
  the text stands still.
- **Shaders that react.** Shader code can use `typing()`, `output()` and
  `mouse()`, and Create with AI knows about them. New built-in shaders show
  it: **Key Ripples**, **Pointer Lantern** and **Output Embers**.
- Shaders look smoother: slow dark gradients no longer show bands.
- Security: a folder with a specially made name (from a download, say) could
  run a command when its folder button was clicked. Such folders get no button.
- Security: on Linux and macOS, other users of the computer can no longer read
  `~/.buttonscli-native` (settings, logs, terminal history).
- Security: updated bundled libraries with published fixes, among them the one
  that reads theme files.
- Fixed: on Windows, a theme named like a device (Con, Nul, COM1) was not saved.
- **Settings → Workspace → Shader detail** draws shaders at half resolution
  for about a quarter of the shader work. Auto does that by itself on
  computers without a graphics chip.
- Shaders that use the previous frame (`prev()`) take at most 33 MB per pane
  (it was 133 MB on a 4K screen), and give it back when they are not shown.
  Feedback is now on in new profiles.
- **Help mode.** Click **? Help mode** at the top right and point at any
  button, panel, pane or Settings tab: a card says what it does and how to use
  it. Menus such as **◐ Look** open by pointing, so you can explore what is
  inside, and clicks do nothing, so nothing changes by accident (**Settings**
  still opens). **Esc** leaves.
- **A short tour on first start.** It lights up the main parts of the window
  one at a time. Skip it any time; **Help → Take the tour** shows it again.
- **Much lighter on Linux.** Memory at a prompt drops from about 400 MB to
  under 200 MB: installed fonts are no longer copied into memory (this helps
  Windows and macOS too), and OpenGL is not started when Vulkan is enough.
- **Much less CPU without a GPU** (virtual machines, remote desktops). Only
  the part of the window that changed is redrawn, so a spinner in a pane
  no longer costs a full-window redraw. Shaders and effects are limited to
  10 FPS there, whatever the FPS limit says, and a first start suggests the
  **Minimal** look.
- Every machine draws less: terminal output caused two redraws instead of
  one, and animations below 60 FPS drew extra frames between their steps.
- **Left panel separators, gaps and full-width buttons.** The left command
  editor has a **Type** choice: **Button**, **Separator line** (with an
  optional label on the line) or **Gap**. Buttons can take a row of their own
  in the compact dock (**Full width**).
- **Per-button colors in the left panel.** Hue, saturation, brightness and
  text contrast sliders shift one button's colors relative to the current
  theme, with a live preview. No new theme is needed, and the button follows
  theme changes.
- **AI Help pastes into the terminal again.** Every command in an answer has
  **Paste** and **Paste + Enter** beside it; before, they appeared only when
  the AI replied in one exact format. Loops and other multi-line scripts paste
  as one block, copied `$` prompts are removed, and sample output gets no
  buttons. The code boxes follow the theme and are easier to read.
- **AI Help → Add to left panel.** Code blocks in answers get a button that
  adds each command as a left-panel button (a `# comment` above a line names
  it; `Label :: command` and `--- Title` lines work too), and suggested
  commands get one as well. Ask AI Help to "fill my left panel with server
  maintenance commands" and add the whole block with one click. Added buttons
  type their command without pressing Enter.
- **Copied to clipboard** is bigger, uses the pane hover label's font, and
  has a thin outline around its backing.
- Folder buttons are more reliable: `cd app && ls`, `sudo ls` and `\ls`
  count as listings, `ls /var/www` gives buttons that `cd` into
  `/var/www/<name>`, `ls a b` gives none (the folders are ambiguous), and
  output of later commands (`docker ps`, `git log`) no longer adds folders.
  Long listings work with any `--time-style` and with `eza -l`.
- Saved shaders keep their identity: renaming one and choosing **Update in
  shader list** updates it instead of adding a second entry, and the new
  **Fork** button saves a separate copy ("Name v2") that leaves the original
  alone. Hovering a saved shader in the Pattern list shows which themes use
  it. Names in the list stay unique.
- Fixed: a copied or imported theme file kept the ID of the theme it came
  from inside the file.
- Fixed: ButtonsCLI could crash on its next log line when the program that
  started it (a script or an agent) had exited and closed its output.
- Agents can read and change the look through the control API
  (`/v1/look`, `/v1/look/themes`, `/v1/look/apply`, `/v1/look/undo`),
  `buttonsclictl look*` and the MCP `look_*` tools. Nothing changes until
  you agree: a **Look change request** window names the agent and the
  theme, with a checkbox for each part (app colors, terminal colors,
  gradient, shader and effects, fonts). **Try it** shows it first (then
  **Keep** or **Put back**); you can also decline or block that agent until
  restart. Agents never change Calm or the shader switch.
- **Look → Undo look change** takes back the newest look change: themes,
  pane themes and fonts, bar colors, bundles, Shuffle and Look presets.
  Every look change is recorded with what made it (logged as
  `buttonscli::looks`); Settings → Debug shows why each pane looks the way
  it does and can copy it all as JSON.
- Bundles, Shuffle and Look presets now change the look the same way as the
  Library buttons, so an unsaved theme edit is kept (saved under the next
  numbered name) whatever replaces it, and closing a pane that is being
  edited saves the edit.
- Bundles save the shared font too, and put it back when applied.
- Theme files that do not load get **Fix with AI** in Settings → Themes:
  your theme model corrects the file, and you see the changes before
  saving. The old file is kept as a backup.
- Theme bundles that cannot be loaded are now listed in Settings → Theme
  bundles with the reason, and unreadable ones get **Fix with AI** too.
- Before `native.json` or a theme file is replaced or deleted, a copy goes
  to `~/.buttonscli-native/debug/backups/` (the newest 2000 copies are
  kept). Loading no longer cuts long bundle, shader or pane lists.
- Theme files and theme bundles now have a format version, and outside
  files are checked when they come in. A theme or bundle made by a newer
  ButtonsCLI is refused with that reason instead of being half-read, and
  is never overwritten: newer bundles stay in `native.json` unchanged.
  Importing a theme says what in it was ignored (for example a color that
  is not `#rrggbb`); personal themes and bundles log it. A broken bundle no
  longer stops `native.json` from loading.
- Fixed: a theme color such as `#éa` crashed the color reader.
- Fixed: the theme editor's live preview could leave its temporary theme
  behind in a closed tab, a saved bundle or the saved pane looks, and some
  actions during a preview put the pane back on its old look. A preview now
  only changes what is drawn until you save, including a theme's window
  settings (opacity, corner radius, row banding) when you edit the shared
  theme.
- **AI Help → New chat** starts a blank conversation (the AI forgets the
  old one); the chosen terminal and options stay.
- Library theme buttons now behave the same from any state. **Apply** (with
  Terminal colors ticked) changes every pane, including panes that had a
  theme of their own (after a bundle, Apply used to change only the app
  colors). **Theme all** is now called **All terminals**: every pane, app
  colors unchanged.
- Fixed: the status bar and the left panel could keep a background color
  picked for an older theme after a bundle or **All terminals**, so they
  disagreed. Bundles now save those bar colors; older bundles that set an app
  theme clear them.
- Fixed: Settings → Themes named the shared theme ("Loaded: …") while
  editing one pane, and **Rename theme…** renamed that shared theme. The
  header now says **Pane N theme** or **Shared theme** and renames the one
  being edited. The "Saved … to the shader list" note no longer lingers
  after picking another shader or pane.
- Fixed: **Invert text and backing colors** lost its colors when custom
  backing colors were on (they are now set aside while Invert is on and come
  back after), and with **Whole lines** every line used the plain text
  color; each line now takes the color of its first character.
- Fixed: Library **Apply**, **Theme all** and applying a bundle threw away
  an unsaved edit of one pane; it is saved under the next numbered name,
  as switching panes does.
- Fixed: Library **Calm** did nothing unless Gradient or Effects was ticked
  under Apply to, and **Apply** turned Calm off. Calm now always turns it
  on and Apply leaves it alone. Apply, Calm and Theme all say what they
  change.
- Fixed: a bundle loaded later could show other fonts: panes without a font
  of their own saved none and took whatever the shared font was by then.
  Bundles now keep each pane's font, and loading one names any font that
  is not installed (Recursive Mono Casual is used instead).
- **Shell integration**: PowerShell, bash, zsh and fish tabs mark each
  command's start, end and exit code (OSC 133). The agent `run` tool waits
  for the real finish and returns `exitCode` and the command's output; new
  `commands` route/tool/CLI command lists recent commands. A command that
  finishes out of view marks its tab with ✓ or ✗ and the exit code, and long
  ones show a message and flash the taskbar (Settings → Workspace).
- **MCP `batch`** runs up to 20 tool calls in one call, stopping at the
  first error or failed command.
- **Look → Basic**: a new first stop that makes every pane plain black and
  still (no shaders, Motion 0%), uses the bundled Recursive fonts across the
  app and keeps text at 7:1 contrast. New built-in theme **Readable Black**.
- The status bar's **✦ Shader** menu has the shader's own **Animate** and
  **Speed** (the same setting as Settings → Themes → Shaders). Motion %
  multiplies that speed, so a low Speed was why Motion seemed to do little.
- Fixed: the shader window (File → New shader window) ran at a few frames a
  second and ignored Motion. It now has its own clock at the FPS limit,
  follows Motion, and keeps animating while the main window is minimized.
- **Experimental**: Settings → Experimental → folder names in an `ls`/`dir`
  listing can become buttons inside the terminal; click one to `cd` into it.
- New built-in themes, shaders and bundles from the author's profile.
- **Readable text presets**: Backing options → **White on black** / **Black
  on white** put a solid backing and a fixed text color in every pane, over
  any shader. **Theme colors** goes back. Backing colors also have **Black**
  and **White** presets, and a pane's own theme colors can be overridden.
- **Text color**: Backing and text colors… → **Own text color** draws text
  in one color (optionally colored ANSI text too).
- **Auto contrast**: keeps every glyph at a minimum WCAG contrast ratio
  against what is drawn behind it (default 4.5:1, the AA level), moving
  only the text that falls short toward white or black.
- Text backing defaults to 100% opacity and feather 20; feather goes up
  to 30. Settings → Experimental now shows the backing options inline.
- **Row banding** (status bar ±) now applies to every pane, including
  unfocused panes and themes with effects off. While it is on, panes show
  plain bands instead of their shaders; 0 brings the shaders back.
- **Theme editor → Quick adjust**: Hue, Saturation, Brightness and Contrast
  sliders move all terminal colors (or all interface colors) at once, with
  Reset. Results are a normal draft you can keep as a new variant.
- Cancel, Discard, Undo and Revert buttons in theme generation, the theme
  editor and Settings now ignore the theme (white on black), so they stay
  readable even when a generated theme is not.
- **Profiles**: the Profile menu can create a new blank profile and rename
  profiles that are not active.
- File → Apply theme bundle and the status-bar Bundles menu scroll when the
  list is taller than the window, with a visible scroll bar; the status-bar
  list was opening only a few rows tall.
- Fixed: with Auto UI size on a 2560x1440 monitor at 100% scaling, the window
  kept switching between two sizes many times a second.
- Fixed: saving more than 64 theme bundles or saved shaders silently lost the
  extra ones. Up to 512 of each are kept now, and saving past that says so.
- **Theme editor → Shader background** switch: turn a theme's shader off to
  see its gradient or plain background (turning it on restores the same
  shader). "Use gradient" notes when the shader hides the gradient.
- Theme editor (Edit tab) says when edits don't reach a pane, for example
  after a bundle gives every pane its own theme, with **Use on the whole
  app**. Quick adjust's interface sliders are off while editing one pane
  (app colors are shared), and the sliders are more robust to theme files
  that list ANSI colors or leave some out.
- Fixed: a font picked in Settings → Fonts jumped back to the theme's older
  font whenever the theme editor previewed or saved (each Quick adjust slider
  move). The editor now keeps the fonts in use, saving a theme stores them,
  and Revert no longer undoes a font change.
- **Arrange left commands**: the ✎ button in the left panel's header turns
  its buttons into drag handles; drop one above or below another to move it.
- **Feature flags tab** (local `admin` flag): Settings → Feature flags turns
  the local flags in `feature-flags.json` on and off, applied at once.
- **Shader window** (local `shader_window` flag, off by default): File → New
  shader window opens a window with only a shader in it.
- **AI chat** (local `rich_chat` flag, off by default): View → AI chat, a
  chat window without a terminal where the model can style words with
  sizes, fonts, colors, gradients and gentle motion through a small,
  whitelisted markup; every glyph keeps a 4.5:1 contrast.

- **Letter outlines**: text backing rings can trace the letters themselves
  instead of a box around them (**Follow letter shapes**, on by default).
- **Outline rings blend**: text backing rings now fade into each other, so
  the rings themselves form a gradient around the text (**Blend %**; 0 keeps
  hard bands), and the text's own panel color fades into the first ring
  instead of ending in a hard box (**Fade from text**). New ring options: Repeat colors, Taper, Gap around text, Round
  corners, Reverse order and Flow (moving colors). Ring width goes up to 24.
- **Text backing colors**: pick up to eight colors for the backing behind
  terminal text, as a gradient, one color per line, or outline rings around
  the text. Set them for all panes in Backing options → Backing colors…,
  or for one pane with right-click → Text backing colors… (saved with that pane's theme and its
  bundles). AI theme generation can suggest them.
- **Command history** (Primary+Shift+H or the pane menu): filter earlier
  commands from bash, zsh, fish and PowerShell history; Enter types one,
  Shift+Enter runs it.
- **tmux** in the pane menu: attach or start a session named after the tab,
  list sessions, or detach, so work keeps running when SSH drops.

- **Copying from full-screen programs** (Claude Code, Codex, htop…) keeps
  the line breaks: rows they pad to the window edge no longer paste as one
  long line full of spaces, and trailing blanks are trimmed.
- A **Copied to clipboard** label appears briefly next to the pointer after
  copy-on-select, right-click copy or the Copy shortcut, on a feathered
  backing so it stays readable over any shader.
- **UI size**: Auto keeps Retina/HiDPI screens (MacBooks, 150%+ scaling) at
  100% instead of shrinking them, and the slider waits until you let go
  before resizing.
- **No more 10-pane cap**: show as many panes as fit the window and font
  (a sanity guard of 64 remains); the control API accepts up to 64.
- OpenRouter requests carry app attribution (ButtonsCLI's URL, name and
  category); other providers are unchanged.

- **◐ Look menu** now also has window opacity, text backing opacity, the
  display language and **Test text**: a pane with no shell that shows ANSI
  colors, styles, box drawing, wide characters and emoji, to check a look.
- Outside English, the language entries (Look menu and the Settings tab)
  also say "Language" in English, so a wrong pick is easy to undo.
- Guide: text backing, the pane hover label, the new-tab menu and the
  auto-hiding left dock, with new screenshots (also in the README).

- **More of the app speaks your language**: Settings tabs and pages, the
  theme and shader editor, menus, status bar, tooltips and AI Help now
  translate in all 20 languages (machine translations). Screen readers get
  the translated names.
- Small buttons (status bar, AI Help) no longer cut through Arabic and
  other tall scripts.
- **One-command install**: `curl -fsSL https://buttonscli.com/install.sh | sh`
  (Linux/macOS), `irm https://buttonscli.com/install.ps1 | iex` (PowerShell)
  or `install.cmd` (Command Prompt). Per-user, checksum-verified, adds a
  launcher/Start Menu entry; on Linux it finds missing window libraries and
  offers to install them (`--deps`). `--uninstall` keeps settings.
- **Idle glow for all panes**: Look → Idle glow → All panes turns it on for
  every pane, new tabs included (a pane's menu can still opt out). Quiet and
  ramp times now go down to 0.1 s on a log slider, with quick presets.
- **Text backing is on by default** for new installs, so text stays readable
  over any shader without dimming it. Turn it off in the status bar.
- Translations can now be added one language at a time
  (`scripts/i18n-work.py`, `src/i18n/overlay.json`), with a generated
  progress table in `docs/dev/TRANSLATION-STATUS.md`.
- Text backing can swap text/backing colors for a light-text-strip look over any
  shader. The website playground now offers backing, inversion, whole lines,
  opacity and feather controls too.
- Packaged additional personal release-picked themes, shaders and bundles.

- Optional text backing softens shader/gradient backgrounds behind text runs or whole
  occupied lines. Status-bar controls adjust opacity and feathering; Settings →
  Experimental can disable the feature entirely.

- The browser playground starts with a randomly selected featured bundle and
  softens shader and theme changes with a short fade.
- **Standalone shader playground**: a static browser preview with terminal panes,
  shader/bundle browsing, colors and live sliders; export new library picks without
  rebuilding Rust/WASM. Requires WebGPU; runs no shell commands.
- Playground themes now color the surrounding UI; animation has a 1–120 FPS
  slider (default 30). An iframe helper supports configurable width/height and
  suspends offscreen drawing. Older three/four-color palettes use native fallbacks.
- **Save a bundle from the status bar**: the ◆ Bundles menu has a name box and
  Save, so the looks on screen can be kept without opening Settings.
- **Classic effects switch**: Look → Classic effects (also Settings →
  Workspace) turns TV static, scanlines and moving gradients off in every
  pane, whatever the themes say. Shaders are not affected.
- **Applying a theme no longer changes Calm, GPU shaders or the effect
  switches**: a theme saved while Calm was on used to turn Calm back on. The
  status bar button is always called Look.
- **Programs can copy to the clipboard** (OSC 52): programs that capture the
  mouse, such as some AI CLIs, vim and tmux, now reach the clipboard when they
  copy their own selection. Settings → Keyboard turns it off. Programs can
  never read the clipboard.
- **Scroll speed settings**: Settings → Workspace sets the terminal lines per
  mouse wheel step and the wheel speed in Settings and other lists (now 2.5×
  faster by default).
- **Shader editor sections fold**: click a section title in Settings → Themes →
  Shaders to fold it away. Strength and the shader's own sliders also appear
  under the AI results.
- **Experimental: folder navigation** (Settings → Experimental, off by
  default): Up, Back, Home and ls buttons in the left panel, and a button for
  each folder after `ls` or `dir` that changes into it.
- The button editor has a row of symbols (arrows, star, check) to add to a
  label.
- **UI size**: Settings → Workspace scales text, buttons and terminals
  together. Auto picks a size from the monitor (smaller on 1080p/1440p at
  100% scaling).
- **Status-bar and tab menus open only when clicked**: after one menu had
  opened, hovering any other menu button opened it too. Status-bar menus now
  open above their button instead of covering it.
- **Detached Settings can be dragged between monitors**: it no longer fights
  the drag by restoring its saved position every frame.
- **Terminal lines are no longer clipped**: rows were rounded down to whole
  points, so the next line's background covered part of the text with some
  fonts and display scales.
- **Text in buttons is centered for fonts with unusual metrics** (for example
  Code New Roman, saxmono, Serious Shanns).
- **Idle buttons stay visible on themes with close colors**: a button whose
  fill was nearly the panel color had no visible box; it is now separated
  from the panel.

- **Free features without a flag file**: Agent Mode, AI theme/shader generation,
  Quick Secrets and local CLI/MCP control are available to everyone without a
  ButtonsCLI account grant. AI still uses your own provider. Shader Feedback is
  now an optional switch under Create with AI → Options. Debug, Gallery and
  Release picks stay hidden in release builds unless enabled locally.

- **Signed developer notices**: optional status-bar messages and closeable popups
  for security notices and product news, authenticated with embedded Ed25519 keys.
  Opt in during setup or Settings → Workspace; promotions have a separate switch.
  Expiry, replay protection and content limits apply. No automatic installs.
- **New app icon**: the rainbow "bu" made of buttons, on the window, the
  taskbar, Settings and AI Help windows, and the Windows exe (Explorer,
  pinned taskbar buttons, shortcuts). Linux and macOS packages use it too.
- **More built-in looks**: new themes and shaders, and the bundles
  *Water-Desert-Landscapes*, *Bubbles, Fish, Thunderstorm, Coral R* and
  *bluevisions, highres*.
- **Power saving only when minimized**: a visible window that is not focused
  (a second monitor used as a screensaver) keeps its full animation rate.
  Minimized still drops to about one frame a second.
- **Name a generated theme before saving**: the Shaders tab's "Keep it" section
  has Theme name and Shader name boxes, so you do not have to scroll up to rename them.
- **Idle glow** (pane menu → Idle glow): a terminal that has been quiet for a
  while ramps its shader up to a High strength, and output brings it back to
  Low. Set Low, High, the quiet time and the ramp under ◐ Look → Idle glow.
  It is turned on per pane and is not kept across restarts.
- **Shuffle → Shaders only**: change only each theme's shader and keep the
  current colors. Shuffle's theme list is unchanged: it already goes through
  every theme before any repeats. The count under "From" shows how many themes
  the chosen list has.
- **Seed word for Random ideas**: a small box next to "Random ideas" takes an
  optional word or phrase. The shader model may take it as a loose spark, ignore
  it, flip it, or drift from it. Empty means no change.
- New version notice: at startup ButtonsCLI asks GitHub which release is the
  latest, and when it is newer a green **⬆ vX.Y.Z available** link shows in
  the status bar and opens the release page. Nothing is downloaded or
  installed. Turn it off in Settings → Workspace.
- **Shuffle** (status bar → ◐ Look): change the theme every few minutes from
  your favorites, your own themes, themes with a shader or all themes, with
  the colors fading into the next one and shaders fading out and in. It can
  give each pane its own theme, keeps fonts unless asked, and waits while
  Settings is open. It never edits a theme file.
- **◐ Look → Override panes**: one shader Strength for every pane, for very
  bright shaders or a Strength left too high. Themes keep their own value and
  come back when you untick it.
- Fixed: Create with AI results could stop reaching the whole app. After a
  Strength or shader change from the status bar the editor stayed on one
  pane, and panes with a theme of their own (for example Shuffle's per-pane
  picks) ignored the shared theme. The Shaders tab now says so next to the
  results and has a **Use on the whole app** button.
- Shader code has 14 new helpers: `fbm`, `ridged`, `flow`, `voronoi`, `hash2`,
  `rotate`, `polar`, shapes (`sd_circle`, `sd_box`, `sd_segment`, `smin`),
  `fill`/`stroke`/`halo` to draw them, and `tonemap`. See the Shader code
  reference.
- Create with AI writes better shaders: its models get a guide with worked
  examples, each result is drawn once off screen, and a flat, empty, washed-out
  or motionless picture goes back to the writer for another try. Notes say
  what the judge actually answered.
- Safer shaders: helper calls have a per-pixel budget (240) so no shader can
  be too heavy for laptop graphics, a shader the graphics driver refuses is
  skipped with a message instead of closing the app, and a comment that
  mentions `strength` no longer switches off the Strength slider.
- Shaders and effects really run at the FPS setting (60 by default, one
  setting for all panes). Before, a lower **Motion** also lowered the frame
  rate (Motion 50% gave 30 frames a second), and each frame waited a full
  interval after the last one finished, so the real rate stayed well below
  the setting. Motion now only changes speed. Settings → Debug shows how many
  animation frames really came in the last second.
- Fixed: applying a saved theme no longer changes the FPS limit. Theme copies
  used to store the FPS they were saved at and put it back when applied.
- Longer shaders compile: the size limit is four times higher, and a shader
  that is too long or uses something that is not allowed now says which.
- AI model endpoints must use HTTPS unless they are on this computer or your
  local network (`localhost`, `192.168.x.x`, `name.local` and similar), so an
  API key is never sent unprotected over the internet.
- Create with AI → Options: when the judge model is asked (default: only to
  fix compile errors, so a judge model is optional), the picture check, the
  work limit per pixel, and whether shader code may use `var`, `if`/`else` and
  fixed-count `for` loops (now on by default).
- Create with AI writes up to 12 versions at once (was 6), with six new
  directions (Minimal, Layered, Retro, Dreamy, Cosmic, Graphic), and Random
  ideas can suggest up to 12.
- Create with AI → Design → **Theme + shader**: each version also designs a
  matching theme (app and terminal colors, ANSI colors, fonts), so one idea
  such as "halloween" changes the whole look. Cards preview the theme's text
  colors; using one loads both into the draft, which saves as one theme. It
  is the default Design where AI themes are available. The AI Theme
  Generator stays as it was.
- Experiment (Settings → Debug → Shader experiments → Feedback): shader code
  may call `prev(p)` for the color it drew there last frame, for trails,
  ripples and build-up. Create with AI is told about it while it is on. Each
  pane using it keeps two extra frame-sized images on the GPU; a new frame is
  drawn per animation tick, so fades follow the frame rate and pause with
  motion.
- Docs: the shader guide covers loops, the Create with AI options, Theme +
  shader and the feedback experiment; AI setup notes the HTTPS rule and that
  the judge model is optional.
- Updated the TLS libraries (rustls 0.23.46, rustls-webpki 0.103.16,
  webpki-roots 1.0.11) for certificate-checking fixes.

- Version 1.0.0: the native rewrite continues past the old Tauri app's 0.9.x.
  Releases follow Semantic Versioning and pick their own number from commit
  messages (`feat:` → minor, fixes → patch, breaking changes ask first; see
  `docs/dev/RELEASING.md`). Other builds show `1.0.0+<commit>`.
- The status bar wraps onto more rows again when controls do not fit, and no
  longer grows huge after minimize/restore (capped at 40% of the window).
- Workspace messages float over the terminals (no pane resize) and fade after
  5 seconds (Settings → Workspace; 0 keeps them). Hover **SHELL READY** for the
  last message.
- Local logs and crash reports in `~/.buttonscli-native/logs` (About → Open
  logs folder). Nothing is uploaded.
- **Sign in with ChatGPT (recommended)** is offered first in AI providers and
  from AI Help when no provider is set up. A new ChatGPT connection without a
  model uses the second-newest model from the live list until you pick one.
- Applying a theme bundle and editing Row banding in the status bar now save
  right away.

- New installs: the first-run dialog also asks for a look (Minimal, Moderate,
  Showoff). Compact command dock and copy-on-selection are on by default.
- Status bar: **Motion N%** scales every pane's shader and gradient motion
  (0–200%; 0% holds the frame and stops redrawing). **◐ Look** replaces the
  Calm button and holds the look presets, Calm effects and the GPU shader switch.
- Theme bundles now save and restore Row banding. New built-in bundles:
  summer-storm-winter-autumn and rowbanding-8.
- Agent control without Node: the new `buttonsclictl` console helper (and
  `buttonscli ctl` / `buttonscli mcp`) replaces the Node CLI and MCP server,
  which remain as a legacy option. The MCP server adds tool annotations and
  reports the app version. **Agent Inst.** says whether Node is installed.

### Bug sweep

- Keys: Ctrl+U clears the line. Alt+letter reaches the shell as Meta (Option as
  Meta on macOS too). Ctrl, Alt and Shift with Space, Enter, Backspace, Home,
  End, Insert and F1 to F12 send the usual codes.
- Selecting past the right edge keeps the last character. Links leave out the
  punctuation around them. A terminal is never sized down to one column.
- Enter in the search bar jumps to the next match. Double-click in Command
  history runs the command. Enter unlocks the Quick Secrets vault.
- Saved history and copied output keep short lines, and one locked old file no
  longer stops saving. zsh on macOS keeps its history in the usual file.
- fish 4 commands no longer look like they run forever.
- Passwords and keys after a space are masked in text sent to AI. Provider
  errors show what the server said (Ollama and Google lost theirs).
- Switching profiles applies that profile's shell integration and shader options.
- Folder buttons line up after Chinese, Japanese and Korean names. Fonts
  installed as links (NixOS, Homebrew) are found. Long simulation scenarios are
  no longer cut on load.
- Agent control: `run` answers for the command it sent, a damaged helper file no
  longer stops the control API, and waits end cleanly. `buttonsclictl` sends
  everything after `--` as it is.
- Windows: no console flash when looking for WSL distributions.

## 2026-10-07 — Stable Windows daily-use checkpoint

The recommended source branch is `main`. The core terminal workspace is ready
for daily Windows use; its creator reports daily use and core parity close to
or matching the original app. This is a source checkpoint, not a signed binary
release or a claim that every legacy/AI feature is finished.

### Changed and fixed

- Predictable tab switching replaces the focused displayed slot; pane-count
  changes preserve order. Matching tab/pane numbers, accents and fading hover
  labels make session placement visible without restarting shells.
- Terminal arrows, Tab and Escape stay with the shell. Detached Settings leaves
  terminal input enabled; F6 deliberately moves to workspace controls.
- Fixed selection scrolling and Windows clipboard delivery, including optional
  right-click copy and copy-on-selection; improved paste/IME handling and terminal
  padding. Corrected inherited terminal capabilities for colored full-screen apps.
- Added per-terminal fonts, compact theme browsing and Library / Edit / Generate
  subtabs. Scoped theme preview/save preserves unrelated per-tab appearance and
  unsupported JSON fields; UI letter spacing now affects text and control bounds.
- Fixed wrapped-control alignment and favorite name/star pairing at larger fonts.
- Added bounded history export/expiry, terminal reader accessibility and AI Help
  streaming/retry/cancel/reviewed-action fixtures.
- Added explicit local JSON feature access in optimized builds for testing AI
  Help, palette generation and CLI/MCP control with a normal native profile.
- Documented Cargo Git installation, theme trials and future full-appearance/
  native shader generation. Added newer real Windows workspace screenshots.

### Still in preview or planned

- AI Help and CLI/MCP control are working previews (roughly 70% readiness estimates,
  not measured reliability). Broad provider/client/platform acceptance remains.
- AI generation currently creates palette drafts; full appearance generation,
  native Shader Lab/WGSL and theme collections remain planned.
- Live shells and per-tab appearance are session-only. General profile switching,
  signed downloadable releases, hosted access, automatic updates and rollback
  are unfinished. Linux/macOS interaction and long-duration soak coverage remain.

See [README readiness](README.md#current-status) and [limitations](docs/LIMITATIONS.md)
for scope.

## Earlier native rebuild

Historical implementation notes follow. The October 7 readiness notes above
supersede older access descriptions: local JSON flags now enable release
testing, and old hosted feedback/runtime-config paths are disabled.

- Added free saved theme favorites with a section in Themes, stars on theme cards,
  and a status-bar menu, plus a quick random-theme button for the focused terminal.
- Added free per-pane right-click menus for themes, selection/buffer actions,
  rename, auto-tile membership, and close, with stable session targeting.
- Added free terminal-name hover labels with separate font, size, weight, and
  opacity controls in Workspace settings.
- Fixed rapid Windows terminal closure leaving shells running. Each pane now
  owns a Windows job for its shell and descendants, including on host exit.
- Repaired native and WASM strict Clippy migration gates without disabling lints,
  and removed a post-Rust-1.85 API usage from Windows shell discovery.

- Added free Help → Send Feedback with a reviewed redaction preview, one-shot random request IDs, no terminal attachments, and visible failure handling that preserves the draft. The native app emits no routine product analytics events; see `docs/PRIVACY-AND-FEEDBACK.md`.
- Added a free read-only Guides window with bundled offline Quick Start and AI Help guides, plus an explicit bounded HTTPS Markdown fetch from the trusted ButtonsCLI guide path.
- Added internal, debug-only Quick Secrets with a profile-bound encrypted vault, Argon2id key derivation, explicit confirmed reset, auto-lock, and reviewed single-line paste to a selected terminal. Release builds keep the feature hidden; terminal echo may still put pasted text in output.
- Added free optional email-code account sign-in, with session tokens held in the operating system credential store, online session restoration, sign-out, and five-minute entitlement refresh. Failed or expired checks close server grants; sign-in alone does not unlock paid features.
- Added background runtime-config refresh for native feature rollout flags. Pro defaults closed and failed refreshes clear cached flags.
- Preserved enabled legacy Shader Lab flags in imported themes and added a localized warning in Themes settings. Native rendering does not execute those GLSL shaders; see the Shader Lab renderer decision.
- Added a Pro-gated AI theme generator to Themes settings. It sends a bounded style brief and selected color palette to the active configured provider, checks schema and text contrast, allows one correction attempt, and keeps results as reviewable drafts until selected. Existing fonts, effects and unknown theme fields are preserved; saving always creates a new collision-safe file.
- Added free row banding to native terminal themes, with editable color and opacity; the overlay follows actual terminal cell height and respects master-off/focused-pane effect settings. Documented why faithful HSync needs a separate offscreen renderer spike.
- Added configurable simple noise to native themes with bounded pixelated rendering, FPS and brightness controls, and an optional idle ramp based on visible terminal activity. The original TV-noise fields have no source runtime renderer and remain unsupported.
- Added repeating linear, radial, and conic gradients to the native renderer and personal-theme editor. The effects master-off setting now also stops gradient animation, and an optional focused-pane policy suppresses background effects on other panes.
- Added saved Windows main-window opacity control with explicit capability information on other platforms. Imported legacy opacity values are mapped into the native preference and clamped to 25–100%.
- Added the Cool Stuff installer preview, bundled Windows/Ubuntu/macOS scripts, safe copy/type-only commands, and the five source-matched provider links. Typing never presses Enter.

- Added offline system-font discovery and free profile-local `.ttf` / `.otf` import. Invalid fonts are rejected before registration, missing selections use bundled fallbacks, and terminal regular/bold faces remain distinct.
- Added a free, non-AI personal theme library with a visual editor, scoped live preview, safe JSON import/export, save, and confirmed delete. Unknown theme fields are retained, and theme changes do not restart terminal sessions.
- Expanded Windows shell discovery with WSL and individual installed WSL distributions. Custom shell command lines now preserve quoted executable paths, embedded quotes, empty arguments, and Windows backslashes; failed profile launches keep their actionable error instead of silently switching shells.
- Added a first-run language chooser and Settings control to follow the system locale or select one of 21 bundled app languages, plus an offline Hangul font fallback. Original-profile imports preserve language mode and manual locale; unmatched native labels safely fall back to English.
- Moved Settings into a separate native viewport with an in-window fallback, live theme/font preview, and explicit Keep Changes / Revert and Close actions. Reverting restores app preferences and per-terminal theme choices without touching live terminal sessions.
- Added saved command-dock resizing and compact SSH buttons, optional auto-hide with a peek rail and overlay, terminal zoom/reset controls, and a status-bar calm-effects switch.
- Original-profile import now projects the supported command-dock width, compact, auto-hide, delay, opacity, and peek settings into native preferences.
- Added focused-terminal regex search across wrapped lines and scrollback, with next/previous navigation and visible match highlights. Added select-all and a native clear-screen action that keeps the shell running.
- Added a previewed, read-only import from the original ButtonsCLI settings folder. Import creates a separate native profile with compatible settings, command and SSH presets, and valid personal themes. An identical repeat is skipped; changed source content gets a new destination.
- Added a first-run import offer and selection of another original profile in Settings. Provider names, endpoints and models import with the profile. An unchecked option can transfer matching API keys to the OS credential store; runtime/auth files remain excluded.
- Added editable named AI provider settings with active provider selection, endpoint and model fields, plus OS-stored or session-only API keys. Keys are not saved in native settings files.
- Added explicit provider connection tests and optional model discovery. Requests run in the background, stop at redirects, time out after 20 seconds, and cap response bodies at 1 MiB.
- Added a separate AI Help window with streamed answers, bounded in-session conversation history, retry, and optional previewed terminal context. Context is sourced from the selected terminal's existing screen/scrollback grid and redaction is best effort.
- Added editable app shortcuts under Settings, with keyboard recording, duplicate detection, clearing and reset. Ctrl+C and Primary+C without Shift remain reserved for terminal interrupt.
- AI Help can suggest up to two commands or supported terminal keys. Sending each suggestion requires an explicit review action and rechecks its pinned terminal session ID. Commands are inserted literally and Enter is sent only when the user chooses Insert + Enter.
- Kept provider requests behind the Pro `aiHelp` feature gate. This build has no entitlement service yet; debug builds have an explicit environment-only development override.
- Added the Pro `automationRemoteControl` local API on an ephemeral `127.0.0.1` port. It provides status, tab list/create/rename, bounded output reads, send/run/key actions, layouts, and active-profile presets through the app-thread session dispatcher.
- Added an `Agent Inst.` status-bar handoff, a native per-instance discovery descriptor, and an optional version-pinned Node CLI installed under `~/.buttonscli-native/helpers/`. Handoff text selects one exact native descriptor and never includes its token; the helper does not fall back to the original app.
- Added an optional stdio MCP server for the same Pro-gated local control API. The copied setup points to the native control directory, selects only one live instance, and keeps its descriptor token out of MCP configuration and logs.
- Added a single-reader raw PTY output observer with a 200,000-character per-session tail and activity metadata. Native CLI input supports raw, bracketed, and paced UTF-8 delivery; quiet waits report observation state, not a shell exit code.
- Kept remote control unavailable by default in release builds until entitlement integration exists. Debug builds can opt in with `BUTTONSCLI_NATIVE_DEV_REMOTE_CONTROL=1`.
- COL, ROW and GRID panes now wrap within minimum viewport bounds. Overflow sessions stay open and reachable through tabs, and resizing back restores the larger layout.
- Added a per-pane scrollbar driven by real terminal scrollback; it hides in alternate-screen and mouse-reporting modes.
- Pane dividers remain visible when idle and can inherit the active app theme or use a saved custom color and painted width.
- Added a saved 0–16 point corner radius for tabs and app chrome in Theme Settings.
- Theme Settings can assign a theme to one terminal, apply a theme to all open terminals and new tabs, or randomize the current or all terminals. Theme changes update live terminals without recreating their PTYs.
