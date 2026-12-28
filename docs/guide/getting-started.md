---
title: Getting started
description: Install ButtonsCLI, open it, and find your way around the window.
---

# Getting started

## Install

**One command** (installs the newest release for your user, no admin rights,
and adds ButtonsCLI to your app launcher or Start Menu):

Linux and macOS:

```sh
curl -fsSL https://buttonscli.com/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://buttonscli.com/install.ps1 | iex
```

Windows Command Prompt:

```bat
curl -fsSL https://buttonscli.com/install.cmd -o install.cmd && install.cmd && del install.cmd
```

The script checks the download against the release's SHA-256 list. On Linux
it lists any missing window/graphics libraries and offers to install them;
add `-s -- --deps` after `sh` to install them without asking, or
`-s -- --uninstall` to remove ButtonsCLI (your settings stay). Read the script
first if you like: open the same URL in a browser.

**Download** instead: get the file for your system from the
[GitHub Releases](https://github.com/detroittommy879/buttonscli-native/releases/latest)
page — a `.zip` for Windows, a `.tar.gz` or AppImage for Linux, or the macOS
`.dmg`. These builds aren't code-signed yet, so Windows SmartScreen and macOS
may warn the first time; the one-command install avoids most of that.

**Build with Rust**: install current stable Rust and Git, then:

```sh
cargo install --git https://github.com/detroittommy879/buttonscli-native.git --branch main --locked --bin buttonscli
buttonscli
```

Run the same command again to update. Linux needs a few system packages; see
[Building](../dev/BUILDING.md).

## The window

<!-- IMAGE: window-tour.png — annotated full window: tab bar (top), panes,
     command dock, SSH dock, status bar (bottom) with Favorite themes menu. | alt: The ButtonsCLI window with its parts numbered: 1 tabs, 2 command dock, 3 panes, 4 status bar -->
![The ButtonsCLI window with its parts numbered: 1 tabs, 2 command dock, 3 panes, 4 status bar](images/window-tour.png)

| Area | What it does |
| --- | --- |
| **Tab bar** (top) | One tab per terminal. The colored tab is the one getting your typing. |
| **Panes** (middle) | The terminals on screen, arranged as columns, rows or a grid. |
| **Command dock** | Your buttons. Click one to type its command. |
| **SSH dock** | Buttons for servers you connect to. |
| **Status bar** (bottom) | Favorite themes, random theme, **Shuffle**, **✦ Shader** and **◆ Bundles** quick menus, profile, layout and Settings. |

Right-click almost anything — a tab, a pane, a button — for its menu.

## Find out what something does

- **The tour** runs the first time you start ButtonsCLI. It lights up the main
  parts of the window one by one: **Next**, **Back** or **Skip** (or the arrow
  keys and Esc). See it again with **Help → Take the tour**.
- **Help mode** explains whatever you point at. Click **? Help mode** at the
  top right, then move the mouse over buttons, panels and panes. Menus such as
  **◐ Look** open by themselves so you can point at what is inside. Clicks are
  off, so you can't change anything by accident; only **Settings** still opens,
  and works as usual. Press **Esc** or click **? Help mode** again to leave.

## First five minutes

1. Press **Ctrl+Shift+T** (Command+Shift+T on macOS) a couple of times to open
   more terminals. They tile automatically.
2. Right-click a pane → **Random theme** until you see one you like.
3. Open **Settings** (**Ctrl+Shift+,**) → **Themes** → **Shaders** and turn on
   **Shader backgrounds on (GPU)**.
4. Pick a **Pattern**, or try **Create with AI** after you
   [set up AI](ai-setup.md).
5. Click **Save current looks** under **Library → Theme bundles** to keep the
   set. See [Theme bundles](theme-bundles.md).

## Keyboard shortcuts

Primary is Ctrl on Windows/Linux and Command on macOS.

| Action | Shortcut |
| --- | --- |
| New / close / reopen tab | `Primary+Shift+T` / `Primary+Shift+W` / `Primary+Shift+U` |
| Copy / paste | `Primary+Shift+C` / `Primary+Shift+V` |
| Settings | `Primary+Shift+,` |
| Command history | `Primary+Shift+H` |
| Move focus from the terminal to the app controls | `F6` |
| Quit | `Primary+Shift+Q` |

Change them in **Settings → Shortcuts**. Arrows, Tab and Escape always go to
the terminal, so shell programs work normally.

## Where your stuff is saved

Everything lives in `~/.buttonscli-native/` (on Windows,
`%USERPROFILE%\.buttonscli-native\`). Personal themes are in
`profiles/<profile>/themes/`. Running shells are not restored after a restart;
settings, buttons, themes, bundles and saved shaders are.
