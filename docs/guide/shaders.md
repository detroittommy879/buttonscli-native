---
title: Shader backgrounds
description: Animated GPU backgrounds behind the terminal text — patterns, colors, sliders and your saved shader list.
---

# Shader backgrounds

A shader is a small program that paints an animated picture behind the
terminal text, on the GPU. ButtonsCLI comes with 34 patterns, can run your own
code, and can have AI write new ones ([AI shaders](ai-shaders.md)). Text
always draws on top, and the **Strength** slider keeps it readable.

![Blue Triangle Flow: a custom shader of drifting blue triangles behind terminal text](images/themes/blue-triangle-flow.jpg)

Open **Settings → Themes → Shaders**.

<!-- IMAGE: shaders-page.png — the whole Shaders tab: live preview at the top,
     Style section with Pattern picker, Colors row with c1–c5 swatches. | alt: Settings, Themes, Shaders for Pane 1: the live preview, then Pattern, Strength, Scale, Speed and the Colors row -->
![Settings, Themes, Shaders for Pane 1: the live preview, then Pattern, Strength, Scale, Speed and the Colors row](images/shaders-page.png)

*Some looks here are saved with a higher Strength than the default (0.35), so their motion shows in the picture.* Strength fades a shader toward the background color, which keeps text readable. Nothing is stuck at this level: lower it any time.

## The page, top to bottom

1. **Edit for** — which pane you are changing (only shown with 2+ panes).
2. **Live preview** — your shader behind sample text. Every change shows here
   and in the pane right away.
3. **Style** — pattern, strength, motion, colors and sliders.
4. **Create with AI** — describe a look; see [AI shaders](ai-shaders.md).
5. **Code** — the shader's source, for tweaking ([reference](shader-code.md)).

If **Shader backgrounds on (GPU)** is off, panes show the theme's gradient
instead. Turn it on at the top of the page.

## Style

### Pattern

The **Pattern** picker lists, in order:

| Entry | What it is |
| --- | --- |
| **＋ New blank shader** | An empty start for AI or your own code. |
| **Your code** | The custom code this theme has now. |
| **★ Saved shaders** | Shaders you saved to your list (below). |
| **◆ Built-in shaders** | Custom shaders that come with the app. |
| **Presets** | The 34 built-in patterns: Aurora, Lava lamp, Synthwave, Galaxy swirl, VHS tape, CRT static and more. |

<!-- IMAGE: pattern-picker.png — the Pattern dropdown open, showing all five groups. | alt: The Pattern dropdown open: New blank shader, Your code and the built-in shaders -->
![The Pattern dropdown open: New blank shader, Your code and the built-in shaders](images/pattern-picker.png)

Picking a preset sets your code aside; pick **Your code** to get it back.

### Strength, Background, Scale, Speed

- **Strength** — how strongly the shader shows. Lower it if text gets hard to
  read; most looks sit between 0.3 and 0.7.
- **Background** — the terminal background color, right next to Strength:
  at Strength 0 the shader fades to exactly this color.
- **Scale** — zoom the pattern in or out.
- **Animate** and **Speed** — untick Animate for a still picture.
- **Y up** (custom code only) — on by default. Shader code usually treats "up"
  as up; turn it off if an older shader now looks upside down.
- **FPS (all panes)** — how many times a second shaders and effects change,
  for every pane at once (1–240, default 60). **Motion** in the status bar
  changes only their speed, never the frame rate. Lower FPS to save GPU, for
  example while recording with OBS. It's a real cap: typing and mouse moves
  don't make shaders run faster. Settings → Debug shows how many animation
  frames really came in the last second.

### Colors: c1 to c5

Shaders get five colors, **c1–c5**, shown as swatches.

- **Theme's** — the colors come from the theme: c1–c3 from its gradient or
  accent colors, c4 and c5 from its two most colorful terminal colors.
  Change the theme and the shader follows.
- **This shader's** — the shader keeps its own five colors. Click a swatch to
  change one.
- **Copy theme's** — fill this shader's colors from the theme, then adjust.

Switching to **Theme's** does not throw your own colors away; switch back and
they return. Editing a theme swatch switches to **This shader's**
automatically, starting from the theme's colors.

<!-- IMAGE: colors-row.png — the Colors row with Theme's / This shader's and five swatches. | alt: The Colors row: Theme's or This shader's, then the five swatches c1 to c5 -->
![The Colors row: Theme's or This shader's, then the five swatches c1 to c5](images/colors-row.png)

Some presets (the full-color ones like Neon plasma and Tropical) pick their own
colors and ignore c1–c5.

### Sliders

Tick **Sliders for this shader** to see and add sliders. A slider is a named
number the code uses, like `speed` or `fireball_size`. A shader can have up
to four. AI adds them for you when it writes a shader with sliders on.

## Quick controls without Settings

- **Status bar → ✦ Shader** acts on the focused pane: Strength, Background
  color, **Use a shader** (your ★ saved list, then ◆ built-ins), and the FPS
  limit.
- **Right-click a pane → Shader** has the same controls for that pane.
- **Status bar → ◆ Bundles** applies a saved (★) or built-in (◆) bundle.

These change only that pane, the same way **Edit for: Pane N** does, and the
change stays on that pane, also after a restart, until you save or undo it.

**◐ Look → Override panes** sets one Strength for every pane's shader at
once, whatever each theme says; moving its slider turns it on. Nothing is
saved into the themes, so unticking it puts each pane's own Strength back.
While it is on, the pane Strength sliders are greyed out.

**Idle glow** makes a quiet terminal stand out. Turn it on for one pane in
its right-click menu. While the terminal prints, its shader sits at **Low**;
after it has been quiet for a while, the shader ramps up to **High**, and new
output brings it back down. Set Low, High, the quiet time and the ramp time
under **◐ Look → Idle glow**. While it is on, that pane's Strength slider is
greyed out, and **Override panes** wins over it. It is not kept when you
restart the app.

<!-- IMAGE: status-shader-menu.png — the ✦ Shader menu open: Strength,
     Background color, Use a shader list and the FPS limit. | alt: The status bar's Shader menu: Strength, Background color, Use a shader, Shader settings and the FPS limit -->
![The status bar's Shader menu: Strength, Background color, Use a shader, Shader settings and the FPS limit](images/status-shader-menu.png)

## Text trails

**◐ Look → Text trails** lets text that scrolls away, or that you clear, fade
out slowly behind the live text, in every pane:

- **Fade** — old text stays in place and dims.
- **Smoke** — it rises and curls.
- **Trippy** — it swirls outward and changes color.
- **Drip** — it runs down the pane.

**Trail length** and **Trail strength** appear once a style is picked. Lower
the strength if live text gets hard to read. Trails are off by default, need
no shader background, and draw nothing while the text stands still. Calm and a
Motion of 0% hide them.

## What shaders can do

A shader decides the color of every pixel, many times a second. Mixing a few
kinds gives most of the effects you see online:

| Kind | What it gives | Here |
| --- | --- | --- |
| Patterns and noise | Clouds, water, fire, marble, aurora | `flow`, `fbm`, `ridged`, `voronoi` |
| Shapes | Crisp or glowing circles, boxes, lines that melt together | `sd_circle`, `smin`, `halo` |
| Many small things | Snow, rain, sparks, fireflies | `hash` with tiles, or a `for` loop |
| Feedback | Each frame builds on the last: trails, ripples, ink that spreads. Much of the "it keeps evolving" look | `prev(p)` |
| Reactive | Answers to typing, output and the pointer | `typing()`, `output()`, `mouse()` |
| Text effects | Uses the text itself | Text trails |
| 3D by ray marching | Tunnels, landscapes, solid shapes | Small scenes, with a `for` loop |

Not possible yet: bending or blurring the live text (old curved CRT screens),
pictures and video as input, sound, and simulations with several stages.

## Your shader list

Save shaders you like so they show up in **Pattern → ★ Saved shaders** for
any theme or pane:

1. Type a name in the name box under Pattern (or leave it empty for
   *Shader 1, 2, …*).
2. Click **Save to shader list**. Its colors are saved with it.
3. Later, **Update in shader list** saves changes; **Remove from list**
   deletes it from the list (themes already using it keep their copy).

## Saving

A shader is part of a theme. When you are editing **All panes**, saving the
theme saves the shader. When you are editing one pane, your changes stay on
that pane until you save them into the theme or as a new one, or undo them. To use a shader in many places, save it to
your shader list or a [theme bundle](theme-bundles.md).

## Performance

**Settings → Workspace → Shader detail** sets how finely shaders are drawn.
**Half** does about a quarter of the shader work and is a little softer; text
stays sharp. It helps most with heavy shaders. **Auto** uses half only on computers without a graphics chip.

A plain shader needs almost no memory of its own. Integrated graphics (Intel,
and most AMD laptops) have no memory of their own and borrow from normal RAM,
so the window's own images count there: roughly 25 MB at 1080p and 100 MB at
4K. Shaders that use the previous frame add up to 33 MB per pane, and text
trails up to 16 MB while they fade.

Shaders run on the GPU at the FPS setting (60 by default), and hidden panes
don't draw. If your machine struggles, lower the number of animated panes, untick
**Animate**, or use **Calm** in the Library.

**Motion N%** in the status bar speeds up or slows down every pane's shader
and gradient motion at once: drag it left or right, or double-click to type.
0% holds the current frame and stops redrawing, 100% is each theme's own
speed, and 200% is double. **◐ Look** next to it has Basic, Minimal, Moderate
and Showoff presets (Moderate and Showoff use the
[Everyday looks](theme-bundles.md#everyday-looks)), Calm effects, the GPU shader switch, **Override panes** (one
Strength for every pane), [Shuffle](themes.md#shuffle), which changes the
theme every few minutes, window opacity, the display language and
[Test text](themes.md#text-backing).
