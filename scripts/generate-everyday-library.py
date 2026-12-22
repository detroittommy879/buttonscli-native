"""Regenerate the Everyday looks: calm default themes, their shaders and bundles.

Run from any directory with Python 3 (standard library only). It replaces the
"Everyday / ..." entries and `assets/themes/everyday-*.json`; everything else in
the library stays as it is. The JSON is committed and embedded by build.rs.

House rules: a pane must still look like a normal place to work. Backgrounds stay
dark behind text, movement is slow, nothing flashes, and scenery sits
at the bottom. `everyday_*` tests in src/library.rs check the contrast.
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PREFIX = "Everyday / "

# Bounded WGSL bodies (p.y is -0.5 at the bottom, 0.5 at the top).
MIST = """let sky = mix(c2, c1, smoothstep(-0.35, 0.55, p.y));
var color = sky + c4 * 0.10 * exp(-dot(p - vec2<f32>(0.35, 0.28), p - vec2<f32>(0.35, 0.28)) * 7.0);
for (var i = 0; i < 4; i++) {
    let k = f32(i);
    let x = p.x * (0.9 + k * 0.35) + k * 7.3 + t * (0.012 + k * 0.008);
    let ridge = 0.12 - k * 0.15 + (noise(vec2<f32>(x * 1.6, k)) - 0.5) * 0.26 + (noise(vec2<f32>(x * 5.0, k + 9.0)) - 0.5) * 0.05;
    let land = smoothstep(ridge + 0.006, ridge - 0.006, p.y);
    let body = mix(c2, c3, (k + 1.0) * 0.25);
    let fog = smoothstep(0.0, 0.24, ridge - p.y) * mist;
    let drift = 0.7 + 0.3 * noise(vec2<f32>(x * 2.0 - t * 0.05, p.y * 5.0 + k));
    color = mix(color, mix(body, c4 * 0.55, fog * drift * 0.45), land);
}
return mix(bg, color, strength);"""

DUSK = """let y = p.y + 0.5;
var color = mix(c3, c2, smoothstep(0.0, 0.42, y));
color = mix(color, c1, smoothstep(0.3, 0.95, y));
let sun = p - vec2<f32>(0.3, -0.52);
color += c4 * 0.24 * exp(-dot(sun * vec2<f32>(0.8, 2.0), sun * vec2<f32>(0.8, 2.0)) * 5.0);
let drift = vec2<f32>(t * 0.012, 0.0);
let bank = fbm(p * vec2<f32>(1.1, 5.5) + drift);
let wisps = smoothstep(0.48, 0.78, bank) * smoothstep(0.95, 0.25, y) * clouds;
let lit = smoothstep(0.62, 0.08, y);
color = mix(color, mix(c1 * 1.25, mix(c3, c4, 0.35), lit), wisps * 0.55);
color += c5 * stars(p * 13.0, t * 0.6) * smoothstep(0.55, 1.0, y) * 0.35;
return mix(bg, color, strength);"""

SNOW = """var color = mix(c2, c1, smoothstep(-0.55, 0.45, p.y));
color += c3 * 0.10 * cloud(p * vec2<f32>(1.2, 2.4) + vec2<f32>(t * 0.02, 0.0));
for (var i = 0; i < 5; i++) {
    let k = f32(i);
    let size = 16.0 - k * 2.7;
    let wind = 0.05 * sin(t * 0.25 + k * 1.7 + p.y * 2.0) + t * 0.008 * k;
    let q = vec2<f32>(p.x + wind + k * 3.1, p.y + t * (0.022 + 0.011 * k) * fall) * size;
    let cell = floor(q);
    let seed = hash(cell + k * 17.0);
    let spot = 0.28 + 0.44 * hash2(cell + k * 31.0);
    let r = (0.035 + 0.05 * seed) * (1.0 + k * 0.12);
    let d = length(fract(q) - spot);
    let soft = 1.0 - smoothstep(r * (0.75 - k * 0.12), r * 1.5, d);
    color = mix(color, c5, soft * step(1.0 - amount, seed) * (0.26 + 0.05 * k));
}
return mix(bg, color, strength);"""

RAIN = """var color = mix(c2, c1, smoothstep(-0.5, 0.4, p.y));
color = mix(color, c3, 0.38 * cloud(p * vec2<f32>(1.0, 2.2) + vec2<f32>(t * 0.025, t * 0.01)));
for (var i = 0; i < 3; i++) {
    let k = f32(i);
    let wide = 64.0 - k * 17.0;
    let x = (p.x + p.y * 0.10) * wide + k * 13.0;
    let column = floor(x);
    let seed = hash(vec2<f32>(column, k + 3.0));
    let y = p.y * (1.5 - k * 0.25) + t * (0.55 + 0.25 * k + seed * 0.2) + seed * 9.0;
    let on = step(1.0 - amount, hash(vec2<f32>(column, floor(y) + k * 7.0)));
    let head = fract(y);
    let streak = smoothstep(0.0, 0.03, head) * smoothstep(0.30, 0.03, head);
    let line = 1.0 - smoothstep(0.03, 0.16, abs(fract(x) - 0.5));
    color = mix(color, c5, line * streak * on * (0.16 + 0.08 * k));
}
let pool = smoothstep(-0.24, -0.5, p.y);
let g = vec2<f32>(p.x * 5.0, p.y * 14.0);
let cell = floor(g);
let age = fract(t * 0.32 + hash(cell) * 5.0);
let ring = abs(length((fract(g) - 0.5) * vec2<f32>(1.0, 0.95)) - age * 0.42);
color += c4 * (1.0 - smoothstep(0.01, 0.05, ring)) * (1.0 - age) * pool * 0.30;
return mix(bg, color, strength);"""

STORM = """let y = p.y + 0.5;
let far = fbm(p * vec2<f32>(1.3, 2.4) + vec2<f32>(t * 0.018, 3.0));
let near = fbm(p * vec2<f32>(2.1, 3.6) + vec2<f32>(t * 0.04, 8.0) + far);
var color = mix(c3, c1, smoothstep(0.05, 0.75, y));
color = mix(color, c2, smoothstep(0.35, 0.8, far) * 0.75);
color = mix(color, c1 * 0.55, smoothstep(0.4, 0.8, near) * 0.7 * smoothstep(0.1, 0.55, y));
let beat = t * 0.09;
let ph = fract(beat);
let glow = smoothstep(0.0, 0.10, ph) * smoothstep(0.34, 0.10, ph) * lightning;
let spot = vec2<f32>((hash(vec2<f32>(floor(beat), 2.0)) - 0.5) * 1.3, 0.16);
let away = (p - spot) * vec2<f32>(1.0, 1.7);
color += c4 * glow * exp(-dot(away, away) * 7.0) * smoothstep(0.25, 0.75, far) * 0.55;
let x = (p.x + p.y * 0.16) * 70.0;
let seed = hash(vec2<f32>(floor(x), 4.0));
let fall = fract(p.y * 1.6 + t * (0.7 + seed * 0.3) + seed * 8.0);
let line = 1.0 - smoothstep(0.05, 0.2, abs(fract(x) - 0.5));
color = mix(color, c5, line * smoothstep(0.35, 0.04, fall) * step(0.6, seed) * 0.13);
return mix(bg, color, strength);"""

LEAVES = """var color = mix(c2, c1, smoothstep(-0.5, 0.5, p.y));
let sun = p - vec2<f32>(0.55, 0.5);
color += c3 * 0.26 * exp(-dot(sun, sun) * 2.6);
color += c3 * 0.05 * cloud(p * 2.0 + vec2<f32>(t * 0.02, 0.0));
for (var i = 0; i < 4; i++) {
    let k = f32(i);
    let size = 7.0 - k * 1.3;
    let q = vec2<f32>(p.x + 0.06 * sin(t * 0.35 + k * 2.0 + p.y * 3.0) - t * 0.012 * (k + 1.0) + k * 2.7, p.y + t * (0.02 + 0.010 * k)) * size;
    let cell = floor(q);
    let seed = hash(cell + k * 23.0);
    let spot = 0.32 + 0.36 * hash2(cell + k * 41.0);
    let turn = rotate(fract(q) - spot, seed * 6.28 + sin(t * (0.3 + seed * 0.3) + seed * 20.0) * 0.9);
    let flip = 0.55 + 0.45 * abs(cos(t * 0.35 + seed * 15.0));
    let leaf = vec2<f32>(abs(turn.x) / flip, turn.y);
    let along = leaf.y / 0.17;
    let half_width = 0.068 * (1.0 - along * along) * (1.0 - 0.45 * along);
    let edge = 0.008 + 0.006 * k;
    let shape = smoothstep(edge, -edge, leaf.x - half_width) * smoothstep(0.17, 0.14, abs(leaf.y));
    let vein = 1.0 - 0.3 * smoothstep(0.012, 0.0, leaf.x);
    let tone = mix(c4, c5, hash(cell + 5.0)) * vein;
    color = mix(color, tone, shape * step(1.0 - amount, seed) * (0.36 + 0.07 * k));
}
return mix(bg, color, strength);"""

VILLAGE = """var color = mix(c2, c1, smoothstep(-0.35, 0.45, p.y));
color += c5 * stars(p * 15.0, t * 0.5) * smoothstep(0.0, 0.4, p.y) * 0.4;
let far = -0.20 + 0.06 * sin(p.x * 2.3 + 1.0) + 0.02 * sin(p.x * 6.1);
color = mix(color, mix(c1, c3, 0.30), smoothstep(far + 0.004, far - 0.004, p.y));
let hill = -0.31 + 0.035 * sin(p.x * 3.1 + 4.0);
let tx = p.x * 15.0;
let tree = hash(vec2<f32>(floor(tx), 6.0));
let up = (p.y - hill) / (0.06 + 0.075 * tree);
let tier = 0.44 * (1.0 - up) * (0.72 + 0.28 * (1.0 - fract(up * 3.0)));
let pine = step(0.35, tree) * step(up, 1.0) * smoothstep(0.03, -0.03, abs(fract(tx) - 0.5) - tier);
color = mix(color, c1 * 0.55, pine);
let snowfield = mix(c3, c2, smoothstep(-0.30, -0.52, p.y));
color = mix(color, snowfield * 0.62, smoothstep(hill + 0.004, hill - 0.004, p.y));
let hx = p.x * 1.9 + 0.35;
let id = floor(hx);
let house = vec2<f32>((fract(hx) - 0.35 - 0.3 * hash(vec2<f32>(id, 1.0))) / 1.9, p.y + 0.355);
let wall = fill(sd_box(house, vec2<f32>(0.050, 0.030)));
let roof = fill(max(abs(house.x) * 0.62 + (house.y - 0.074), 0.026 - house.y));
let pane = fill(sd_box(vec2<f32>(abs(house.x) - 0.022, house.y), vec2<f32>(0.0095, 0.0115)));
color += c4 * 0.20 * lights * exp(-dot(house, house) * 90.0);
color = mix(color, c1 * 0.7, wall);
color = mix(color, c5 * 0.62, roof);
color = mix(color, c4, pane * lights * (0.88 + 0.12 * sin(t * 0.5 + id * 3.0)));
for (var i = 0; i < 3; i++) {
    let k = f32(i);
    let q = vec2<f32>(p.x + 0.04 * sin(t * 0.3 + k * 2.0 + p.y * 2.0) + k, p.y + t * (0.022 + 0.012 * k)) * (17.0 - k * 4.0);
    let cell = floor(q);
    let seed = hash(cell + k * 19.0);
    let d = length(fract(q) - 0.3 - 0.4 * hash2(cell));
    color = mix(color, c5, (1.0 - smoothstep(0.03, 0.09, d)) * step(0.55, seed) * 0.36);
}
return mix(bg, color, strength);"""

LIGHTS = """let y = p.y + 0.5;
var color = mix(c2, c1, smoothstep(0.0, 0.7, y));
color += c5 * stars(p * 14.0, t * 0.6) * smoothstep(0.25, 0.8, y) * 0.5;
for (var i = 0; i < 3; i++) {
    let k = f32(i);
    let sway = noise(vec2<f32>(p.x * 1.5 + t * 0.05 + k * 5.0, t * 0.03 + k)) - 0.5;
    let base = 0.40 + k * 0.13 + sway * 0.42;
    let above = y - base;
    let rays = 0.55 + 0.45 * noise(vec2<f32>(p.x * 13.0 + sway * 9.0 + k * 11.0, t * 0.16));
    let curtain = smoothstep(-0.035, 0.03, above) * exp(-max(above, 0.0) * (4.6 - k)) * rays;
    color += mix(c3, c4, clamp(above * 2.6 + k * 0.18, 0.0, 1.0)) * curtain * glow * (0.52 - k * 0.10);
}
let ground = 0.055 + 0.025 * sin(p.x * 2.7 + 1.0);
let tx = p.x * 19.0;
let tree = hash(vec2<f32>(floor(tx), 3.0));
let up = (y - ground) / (0.045 + 0.10 * tree);
let tier = 0.46 * (1.0 - up) * (0.72 + 0.28 * (1.0 - fract(up * 3.0)));
let pine = step(up, 1.0) * smoothstep(0.04, -0.04, abs(fract(tx) - 0.5) - tier);
color = mix(color, c1 * 0.35, max(pine, smoothstep(ground + 0.004, ground - 0.004, y)));
return mix(bg, color, strength);"""


def knob(name, low, high, value):
    return {"name": name, "min": low, "max": high, "value": value}


# slug, title, description, light?, chrome (canvas, panel, button, hover, border,
# text, dim, accent), terminal background, gradient fallback, shader.
# shader = (body, five colors, speed, knobs)
LOOKS = [
    ("charcoal", "Charcoal", "Plain dark grey with a quiet blue accent. No movement.", False,
     "#1a1c20 #212429 #2c3037 #3a404a #3b414b #e4e7ec #a2a9b4 #86aede", "#1a1c20", None, None),
    ("linen", "Linen", "Warm off-white paper with dark ink. No movement.", True,
     "#f7f3ea #ece6d9 #fbf8f1 #ddd4c2 #c9bfac #33302a #6a6355 #2f6b62", "#fbf8f1", None, None),
    ("morning-mist", "Morning Mist", "Blue-green hills in slow morning fog.", False,
     "#131c20 #19252a #24343a #31474e #34494f #e3ebea #9fb2b3 #8fc4bb", "#142024",
     "#111b20 #1a2a2f #22363b #1c2d32",
     (MIST, "#17252c #22363c #13201f #8fb0ae #dfeae6", 1.0, [knob("mist", 0.0, 1.5, 1.0)])),
    ("evening-sky", "Evening Sky", "The last light after sunset, with the first stars.", False,
     "#171728 #1f1e33 #2c2a45 #3c395b #3d3a5a #ece8f0 #aca6bd #e8b08e", "#181829",
     "#141629 #231f3a #3a2a43 #4a3340",
     (DUSK, "#121528 #282240 #452d42 #c97f5e #f4e6d2", 1.0, [knob("clouds", 0.0, 1.5, 0.9)])),
    ("first-snow", "First Snow", "Large soft flakes over a deep blue evening.", False,
     "#131c2c #1a2538 #26344b #344663 #35465f #e8eef6 #a3b1c6 #9cc3ea", "#142033",
     "#101a2b #182840 #21344f #2a405d",
     (SNOW, "#111b2d #263b58 #5d7da3 #9cc3ea #eaf2fa", 1.0,
      [knob("amount", 0.1, 1.0, 0.36), knob("fall", 0.2, 2.5, 1.0)])),
    ("spring-rain", "Spring Rain", "Fine rain and slow ripples in soft grey-green.", False,
     "#161e1f #1d2829 #293738 #384b4b #394b4b #e5ebe8 #a4b3ae #a5cba6", "#182123",
     "#141c1e #1d2a2c #27383a #2d4141",
     (RAIN, "#162023 #2a3c3e #435a59 #9dbfb4 #dbe8e4", 1.0, [knob("amount", 0.1, 1.0, 0.55)])),
    ("distant-storm", "Distant Storm", "Slow clouds, light rain and a faint far-off glow now and then.", False,
     "#171a22 #1f232d #2b313e #3b4353 #3b4352 #e6e9ef #a5adbb #e3c48b", "#181c25",
     "#12151d #1f2531 #2b3340 #343c49",
     (STORM, "#171c27 #39445a #3f4a58 #c9b48f #cfdbe8", 1.0, [knob("lightning", 0.0, 1.5, 0.8)])),
    ("autumn-leaves", "Autumn Leaves", "A few leaves turning in warm, low sun.", False,
     "#211812 #2b2018 #3b2d22 #4f3c2d #4f3d2f #f1e8dc #bcab98 #e3a45f", "#231a13",
     "#1c130d #2c1e14 #3d2919 #4a321d",
     (LEAVES, "#1e150f #3a2617 #b87333 #c2592b #d99a3c", 1.0, [knob("amount", 0.1, 1.0, 0.42)])),
    ("winter-village", "Winter Village", "Snow over a small village with its windows lit.", False,
     "#121a2b #192338 #25324c #344564 #34435e #ecf0f6 #a5b2c8 #f0c27b", "#131c2e",
     "#0f1728 #18243c #22324e #2c3f5d",
     (VILLAGE, "#101930 #26395c #7f9bc0 #f7c46c #eef4fb", 1.0, [knob("lights", 0.0, 1.0, 0.9)])),
    ("northern-lights", "Northern Lights", "Slow green and violet light above a line of pines.", False,
     "#0f1a20 #15242b #20343c #2d4852 #2d4650 #e5eff0 #9db3b8 #82d3b0", "#101c22",
     "#0b141c #11242b #173a3b #1f3045",
     (LIGHTS, "#0b1420 #142a36 #2f9f78 #7a5fae #e6f2f0", 1.0, [knob("glow", 0.0, 1.5, 0.85)])),
]

BUNDLES = [
    # Used by the Moderate look.
    ("Calm", ["first-snow", "morning-mist", "evening-sky", "spring-rain"]),
    # Used by the Showoff look.
    ("Four Seasons", ["winter-village", "spring-rain", "distant-storm", "autumn-leaves", "northern-lights"]),
]

NAMES = ("black red green yellow blue magenta cyan white brightBlack brightRed brightGreen "
         "brightYellow brightBlue brightMagenta brightCyan brightWhite").split()
ANSI_DARK = dict(zip(NAMES, (
    "#5b6472 #ec9a94 #a8d19c #e6cb8c #9cbeee #cfb2e4 #96d2d0 #dde2e9 "
    "#a3acb9 #ffb8b1 #c4e8b9 #f6e2ae #bdd6fb #e2ccf4 #b8e8e5 #f7f9fc").split()))
ANSI_LIGHT = dict(zip(NAMES, (
    "#33302a #a8322c #3c6b2a #7d5a0c #2a5c9a #7e3f8c #1c6a70 #6a6355 "
    "#6f685b #bb3a33 #437530 #87610f #3167a8 #8b4a99 #21757b #4a453c").split()))


def custom(title, body, knobs):
    return {"name": PREFIX + title, "expression": body, "y_up": True, "variables": knobs}


def theme(slug, title, description, light, chrome, background, gradient, shader):
    canvas, panel, button, hover, border, text, dim, accent = chrome.split()
    effects = {"masterDisabled": False, "staticEnabled": False, "scanlinesEnabled": False,
               "rowBandingEnabled": False, "simpleNoiseEnabled": False}
    if shader:
        body, colors, speed, knobs = shader
        effects["shaderBackground"] = {
            "version": 1, "preset": "aurora", "strength": 1.0, "speed": speed, "scale": 1.0,
            "animated": True, "colors": colors.split(), "theme_colors": False,
            "custom": custom(title, body, knobs)}
    terminal = {"background": background, "foreground": text,
                "ansiColors": ANSI_LIGHT if light else ANSI_DARK, "useGradient": bool(gradient)}
    if gradient:
        terminal |= {"gradientType": "linear", "gradientAngle": 180.0,
                     "gradientColors": gradient.split(), "gradientAnimation": False}
    return {
        "version": 1,
        "metadata": {"id": f"everyday-{slug}", "name": PREFIX + title,
                     "nativeThemeVersion": 1, "description": description},
        "theme": {
            "mode": "light" if light else "dark",
            "app": {
                "shell": {"background": canvas, "backgroundSecondary": panel,
                          "buttonBackground": button, "border": border, "textMain": text,
                          "textDim": dim, "accent": accent, "accentHover": hover,
                          "paneDivider": {"color": border, "thickness": 2.0}},
                "tabs": {"background": canvas, "idleBackground": panel,
                         "activeBackground": hover, "activeBorder": accent},
                "presetDock": {"background": panel, "buttonBackground": button,
                               "buttonHover": hover, "buttonText": text, "accent": accent},
                "settings": {"background": panel},
                "statusBar": {"background": canvas, "border": border, "text": dim,
                              "warning": "#8a5a00" if light else "#e6cb8c"},
            },
            "terminal": terminal,
        },
        "effects": effects,
    }


def write_json(path, value):
    # Preserve existing file endings; new assets use LF.
    newline = "\r\n" if path.exists() and b"\r\n" in path.read_bytes() else "\n"
    with path.open("w", encoding="utf-8", newline="") as stream:
        stream.write((json.dumps(value, indent=2, ensure_ascii=False) + "\n").replace("\n", newline))


def kept(path):
    return [x for x in json.loads(path.read_text(encoding="utf-8")) if not x["name"].startswith(PREFIX)]


def main():
    bundle_path = ROOT / "assets/library/bundles.json"
    shader_path = ROOT / "assets/library/shaders.json"
    bundles, shaders = kept(bundle_path), kept(shader_path)
    for old in (ROOT / "assets/themes").glob("everyday-*.json"):
        old.unlink()
    for look in LOOKS:
        write_json(ROOT / f"assets/themes/everyday-{look[0]}.json", theme(*look))
        if look[-1]:
            body, colors, _, knobs = look[-1]
            shaders.append({**custom(look[1], body, knobs), "colors": colors.split()})
    for title, slugs in BUNDLES:
        ids = [f"everyday-{slug}" for slug in slugs]
        bundles.append({"name": PREFIX + title, **{key: ids[0] for key in (
            "theme_id", "app_theme_id", "terminal_theme_id", "gradient_theme_id", "effects_theme_id")},
            "panes": [{"theme_id": each, "font": None} for each in ids],
            # Empty and 0 keep the layout the person already has.
            "layout": "", "visible_panes": 0})
    write_json(bundle_path, bundles)
    write_json(shader_path, shaders)
    print(f"Generated {len(LOOKS)} themes and {len(BUNDLES)} bundles.")


if __name__ == "__main__":
    main()
