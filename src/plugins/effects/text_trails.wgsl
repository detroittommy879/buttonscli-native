// Text that has left the screen, fading away. One picture per pane is kept
// and redrawn from itself (`step`), leaving glyphs are stamped into it
// (`glyph_*`), and it is laid over the pane background (`show`).
// Colors are premultiplied, so trails work on light panes too.
struct Trail {
    // Pane rectangle in points: x, y, width, height.
    pane: vec4<f32>,
    // Style, seconds since the last step, fade length in seconds, clock.
    motion: vec4<f32>,
    // Strength; pane rectangle in screen pixels is `screen`.
    look: vec4<f32>,
    screen: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Trail;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

@vertex
fn full(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn read(points: vec2<f32>) -> vec4<f32> {
    let uv = points / u.pane.zw;
    // Nothing flows in from outside the pane.
    let inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    return textureSampleLevel(picture, smooth_sampler, uv, 0.0) * inside;
}

// A gentle, divergence-free swirl: smoke curls instead of bunching up.
fn swirl(p: vec2<f32>, t: f32) -> vec2<f32> {
    let e = 0.05;
    let n = cloud(p + vec2<f32>(0.0, t));
    let dx = cloud(p + vec2<f32>(e, t)) - n;
    let dy = cloud(p + vec2<f32>(0.0, t + e)) - n;
    return vec2<f32>(dy, -dx) / e;
}

// Turns the hue without changing how bright the color looks.
fn turn_hue(color: vec3<f32>, angle: f32) -> vec3<f32> {
    let axis = vec3<f32>(0.57735);
    let c = cos(angle);
    return color * c + cross(axis, color) * sin(angle) + axis * dot(axis, color) * (1.0 - c);
}

@fragment
fn advance(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = position.xy / size * u.pane.zw;
    let dt = u.motion.y;
    let t = u.motion.w;
    let kind = u.motion.x;
    var from_point = at;
    var spread = 0.0;
    if kind > 0.5 && kind < 1.5 { // Smoke
        let curl = swirl(at / 90.0, t * 0.25);
        from_point = at - (vec2<f32>(0.0, -26.0) + curl * 22.0) * dt;
        spread = 1.0;
    } else if kind > 1.5 && kind < 2.5 { // Trippy
        let middle = u.pane.zw * 0.5;
        let curl = swirl(at / 140.0, t * 0.15);
        from_point = at - ((at - middle) * 0.16 + curl * 34.0) * dt;
        spread = 0.35;
    } else if kind > 2.5 { // Drip
        let column = floor(at.x / 5.0);
        let pace = hash(vec2<f32>(column, 3.0));
        from_point = at - vec2<f32>(0.0, 14.0 + 150.0 * pace * pace) * dt;
    }
    var color = read(from_point);
    if spread > 0.0 {
        // Spreads at the same speed at any frame rate.
        let mix_in = clamp(spread * dt * 6.0, 0.0, 0.5);
        let r = 1.6;
        let around = read(from_point + vec2<f32>(r, 0.0)) + read(from_point - vec2<f32>(r, 0.0))
            + read(from_point + vec2<f32>(0.0, r)) + read(from_point - vec2<f32>(0.0, r));
        color = mix(color, around * 0.25, mix_in);
    }
    if kind > 1.5 && kind < 2.5 {
        color = vec4<f32>(max(turn_hue(color.rgb, dt * 1.7), vec3<f32>(0.0)), color.a);
        color = vec4<f32>(min(color.rgb, vec3<f32>(color.a)), color.a);
    }
    // 1/20 left after the fade length; the small constant ends the tail.
    let keep = exp(-3.0 * dt / u.motion.z);
    return max(color * keep - vec4<f32>(0.012 * dt / u.motion.z), vec4<f32>(0.0));
}

@fragment
fn show(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (position.xy - u.screen.xy) / u.screen.zw;
    return textureSampleLevel(picture, smooth_sampler, uv, 0.0) * u.look.x;
}

struct Stamp {
    @builtin(position) position: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn glyph_corner(
    @builtin(vertex_index) index: u32,
    @location(0) low: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) texels: vec4<u32>,
    @location(3) color: vec4<f32>,
) -> Stamp {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let place = (low + size * corner - u.pane.xy) / u.pane.zw;
    var out: Stamp;
    out.position = vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
    out.texel = mix(vec2<f32>(texels.xy), vec2<f32>(texels.zw), corner);
    out.color = color;
    return out;
}

@fragment
fn glyph_ink(in: Stamp) -> @location(0) vec4<f32> {
    let uv = in.texel / vec2<f32>(textureDimensions(picture));
    return in.color * textureSampleLevel(picture, smooth_sampler, uv, 0.0).a;
}
