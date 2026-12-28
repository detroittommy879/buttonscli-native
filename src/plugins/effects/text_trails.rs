//! Text that scrolls away, is cleared or is overwritten leaves a fading
//! trail behind the live text.
//!
//! Each frame the glyphs on screen are compared with the last frame's. Only
//! glyphs that left are stamped into the pane's trail picture, so a still
//! screen stamps nothing: the trail fades out, the picture is freed and
//! nothing is redrawn until text moves again.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use eframe::{egui_wgpu, wgpu};
use egui::{Context, Id, PaintCallback, Rect};
use egui_term::TerminalGlyph;

use crate::settings::{TextTrails, TrailStyle};

const FORMAT_ID: &str = "buttonscli-text-trails-format";
/// 16-bit floats: in 8 bits a slow fade sticks before it reaches zero.
const TRAIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Largest trail picture. Each pane keeps two while its trail fades, so
/// about 16 MB at most; bigger panes use a coarser picture, stretched.
const MAX_PIXELS: f32 = 1_000_000.0;
/// Most glyphs stamped at once (a full 4K screen of small text is ~30,000).
const MAX_STAMPS: usize = 40_000;
/// Copies left along the way when text scrolls several rows at once.
const MAX_COPIES: usize = 6;
const GLYPH_BYTES: usize = std::mem::size_of::<TerminalGlyph>();
/// Fade lengths after which nothing is visible: exp(-3 * 2) is under 1/255
/// of a typical glyph once the shader's constant step is taken off.
const VISIBLE_LENGTHS: f32 = 2.0;
/// A pane missing from this many UI passes is hidden or closed. Counted
/// in passes, not time: an idle window draws none, and clearing the screen
/// after a pause must still leave a trail.
const UNSEEN: u64 = 4;

pub(crate) fn register(ctx: &Context, format: wgpu::TextureFormat) {
    ctx.data_mut(|data| data.insert_temp(Id::new(FORMAT_ID), format));
}

type GlyphKey = ([u32; 4], [u16; 4], [u8; 4]);

fn key(glyph: &TerminalGlyph) -> GlyphKey {
    (
        [glyph.min[0], glyph.min[1], glyph.size[0], glyph.size[1]].map(f32::to_bits),
        [
            glyph.uv_min[0],
            glyph.uv_min[1],
            glyph.uv_max[0],
            glyph.uv_max[1],
        ],
        glyph.color,
    )
}

/// One pane's trail. Shared by the UI, which adds stamps, and the paint
/// callback, which draws them.
#[derive(Default)]
struct Trail {
    pane: Option<Rect>,
    font_height: f32,
    last: Vec<TerminalGlyph>,
    pending: Vec<TerminalGlyph>,
    /// Shader time when text last left the screen.
    changed_at: Option<f32>,
    /// The UI pass the pane was last on screen; see [`UNSEEN`].
    seen: u64,
    frames: Option<Frames>,
}

/// How far the text moved between two frames, in points: the move that
/// matches the most rows, if it explains more rows than standing still does.
fn scroll_distance(old: &[TerminalGlyph], new: &[TerminalGlyph], row: f32) -> f32 {
    use std::hash::{Hash, Hasher};
    // Both frames are cut into rows at the same places, so where the cut
    // falls inside a row does not matter.
    let rows = |glyphs: &[TerminalGlyph]| {
        let mut rows: std::collections::BTreeMap<i32, std::hash::DefaultHasher> =
            Default::default();
        for glyph in glyphs {
            let index = ((glyph.min[1] + glyph.size[1] * 0.5) / row).floor() as i32;
            let hasher = rows.entry(index).or_default();
            (glyph.min[0].to_bits(), glyph.uv_min, glyph.color).hash(hasher);
        }
        rows.into_iter()
            .map(|(index, hasher)| (index, hasher.finish()))
            .collect::<Vec<_>>()
    };
    let old = rows(old);
    let new = rows(new);
    let mut places: HashMap<u64, Vec<i32>> = HashMap::new();
    for (index, hash) in &new {
        places.entry(*hash).or_default().push(*index);
    }
    let mut votes: HashMap<i32, usize> = HashMap::new();
    for (index, hash) in &old {
        for place in places.get(hash).into_iter().flatten() {
            *votes.entry(place - index).or_default() += 1;
        }
    }
    let still = votes.remove(&0).unwrap_or(0);
    votes
        .into_iter()
        // Ties go to the shorter move, so the result never depends on order.
        .max_by_key(|(moved, count)| (*count, -moved.abs(), *moved))
        .filter(|(_, count)| *count >= 2 && *count > still)
        .map_or(0.0, |(moved, _)| moved as f32 * row)
}

/// The glyphs of `old` that are not in `new`, with fainter copies along the
/// way when the text scrolled more than a row.
fn left_behind(old: &[TerminalGlyph], new: &[TerminalGlyph], row: f32) -> Vec<TerminalGlyph> {
    let kept: HashSet<GlyphKey> = new.iter().map(key).collect();
    let gone: Vec<_> = old
        .iter()
        .filter(|glyph| !kept.contains(&key(glyph)))
        .copied()
        .collect();
    if gone.is_empty() {
        return gone;
    }
    let moved = scroll_distance(old, new, row);
    let copies = ((moved.abs() / row).round() as usize).clamp(1, MAX_COPIES);
    let mut stamps = Vec::with_capacity(gone.len() * copies);
    for copy in 0..copies {
        let part = copy as f32 / copies as f32;
        // Faint where the text was, brighter towards where it is now.
        let light = if copies == 1 { 1.0 } else { 0.35 + 0.65 * part };
        stamps.extend(gone.iter().map(|glyph| {
            TerminalGlyph {
                min: [glyph.min[0], glyph.min[1] + moved * part],
                color: glyph
                    .color
                    .map(|channel| (f32::from(channel) * light) as u8),
                ..*glyph
            }
        }));
    }
    stamps
}

impl Trail {
    /// Takes this frame's glyphs. True while there is something to draw.
    fn update(
        &mut self,
        pane: Rect,
        glyphs: Vec<TerminalGlyph>,
        row: f32,
        time: f32,
        length: f32,
    ) -> bool {
        // A moved or resized pane reflows its text: that is not scrolling.
        if self.pane != Some(pane) || self.font_height != row {
            *self = Self {
                pane: Some(pane),
                font_height: row,
                last: glyphs,
                seen: self.seen,
                ..Default::default()
            };
            return false;
        }
        if self.last != glyphs {
            let stamps = left_behind(&self.last, &glyphs, row);
            self.last = glyphs;
            if !stamps.is_empty() {
                self.pending.extend(stamps);
                // Keep the newest if the window was not drawn for a while.
                let extra = self.pending.len().saturating_sub(MAX_STAMPS);
                self.pending.drain(..extra);
                self.changed_at = Some(time);
            }
        }
        // The clock can also jump back (screenshots); start over then.
        let fading = self
            .changed_at
            .is_some_and(|at| (0.0..length * VISIBLE_LENGTHS).contains(&(time - at)));
        if !fading {
            self.changed_at = None;
            self.pending.clear();
            self.frames = None;
        }
        fading
    }
}

type Trails = HashMap<u64, Arc<Mutex<Trail>>>;

fn with_trails<R>(ctx: &Context, with: impl FnOnce(&mut Trails) -> R) -> R {
    ctx.data_mut(|data| with(data.get_temp_mut_or_default(Id::new("text-trails"))))
}

/// Drops a pane's trail and its GPU memory (trails off, motion stopped).
pub(crate) fn forget(ctx: &Context, terminal: u64) {
    with_trails(ctx, |trails| trails.remove(&terminal));
}

/// Drops the trails of panes that are closed or hidden behind another tab.
/// Called once per UI frame.
pub(crate) fn release_unused(ctx: &Context) {
    let frame = ctx.cumulative_pass_nr();
    with_trails(ctx, |trails| {
        trails.retain(|_, trail| {
            trail
                .lock()
                .is_ok_and(|trail| frame.saturating_sub(trail.seen) <= UNSEEN)
        });
    });
}

/// The trail to paint under this frame's text, or `None` while there is
/// none. `row` is the terminal's row height in points.
pub(crate) fn callback(
    ctx: &Context,
    pane: Rect,
    glyphs: Vec<TerminalGlyph>,
    row: f32,
    terminal: u64,
    time: f32,
    trails: &TextTrails,
) -> Option<PaintCallback> {
    let format = ctx.data(|data| data.get_temp::<wgpu::TextureFormat>(Id::new(FORMAT_ID)))?;
    let style = match trails.style {
        TrailStyle::Off => return None,
        TrailStyle::Fade => 0.0,
        TrailStyle::Smoke => 1.0,
        TrailStyle::Trippy => 2.0,
        TrailStyle::Drip => 3.0,
    };
    let length = trails.seconds();
    let trail = with_trails(ctx, |trails| trails.entry(terminal).or_default().clone());
    {
        let mut trail = trail.lock().ok()?;
        trail.seen = ctx.cumulative_pass_nr();
        if !trail.update(pane, glyphs, row.max(1.0), time, length) {
            return None;
        }
    }
    Some(egui_wgpu::Callback::new_paint_callback(
        pane,
        Paint {
            trail,
            pane,
            format,
            style,
            time,
            length,
            strength: f32::from(trails.strength.min(100)) / 100.0,
        },
    ))
}

struct Paint {
    trail: Arc<Mutex<Trail>>,
    pane: Rect,
    format: wgpu::TextureFormat,
    style: f32,
    time: f32,
    length: f32,
    strength: f32,
}

/// Shared by every pane.
struct Pipelines {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    advance: wgpu::RenderPipeline,
    stamp: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = super::shader_background::feedback_layout_for(
            device,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text trails"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shader_helpers.wgsl"),
                    include_str!("text_trails.wgsl")
                )
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text trails"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let glyphs = [wgpu::VertexBufferLayout {
            array_stride: GLYPH_BYTES as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Uint16x4, 3 => Unorm8x4
            ],
        }];
        let build = |vertex: &str,
                     fragment: &str,
                     buffers: &[wgpu::VertexBufferLayout<'_>],
                     format: wgpu::TextureFormat,
                     blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: if buffers.is_empty() {
                        wgpu::PrimitiveTopology::TriangleList
                    } else {
                        wgpu::PrimitiveTopology::TriangleStrip
                    },
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        // Stamps keep the brighter value: text crossing old trails never
        // adds up to a white patch.
        let brighter = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("text trails"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            advance: build("full", "advance", &[], TRAIL_FORMAT, None),
            stamp: build(
                "glyph_corner",
                "glyph_ink",
                &glyphs,
                TRAIL_FORMAT,
                Some(wgpu::BlendState {
                    color: brighter,
                    alpha: brighter,
                }),
            ),
            show: build(
                "full",
                "show",
                &[],
                format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ),
            layout,
        }
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        uniform: &wgpu::Buffer,
        picture: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        super::shader_background::frame_bindings(
            device,
            &self.layout,
            uniform,
            picture,
            &self.sampler,
        )
    }
}

/// A pane's trail picture, twice: each step reads one and writes the other.
struct Frames {
    size: (u32, u32),
    uniform: wgpu::Buffer,
    views: [wgpu::TextureView; 2],
    /// `read[i]` reads picture `i`.
    read: [wgpu::BindGroup; 2],
    latest: usize,
    stepped_at: f32,
}

impl Frames {
    fn new(device: &wgpu::Device, shared: &Pipelines, size: (u32, u32), time: f32) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text trail"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // New textures start empty (wgpu clears them).
        let views = [0, 1].map(|_| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("text trail"),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: TRAIL_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        Self {
            read: [0, 1].map(|index| shared.bind(device, &uniform, &views[index])),
            size,
            uniform,
            views,
            latest: 0,
            stepped_at: time,
        }
    }
}

/// The trail picture's size for a pane of `size` screen pixels.
fn picture_size(size: egui::Vec2) -> (u32, u32) {
    let shrink = (MAX_PIXELS / (size.x * size.y).max(1.0)).sqrt().min(1.0);
    let side = |pixels: f32| ((pixels * shrink).round() as u32).max(1);
    (side(size.x), side(size.y))
}

fn glyph_bytes(glyphs: &[TerminalGlyph]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(glyphs.len() * GLYPH_BYTES);
    for glyph in glyphs {
        for value in glyph.min.iter().chain(&glyph.size) {
            bytes.extend(value.to_ne_bytes());
        }
        for value in glyph.uv_min.iter().chain(&glyph.uv_max) {
            bytes.extend(value.to_ne_bytes());
        }
        bytes.extend(glyph.color);
    }
    bytes
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if resources.get::<Pipelines>().is_none() {
            resources.insert(Pipelines::new(device, self.format));
        }
        let (Some(shared), Some(atlas), Ok(mut trail)) = (
            resources.get::<Pipelines>(),
            resources.get::<egui_wgpu::FontAtlas>(),
            self.trail.lock(),
        ) else {
            return Vec::new();
        };
        let Trail {
            pending, frames, ..
        } = &mut *trail;
        let scale = screen.pixels_per_point;
        let size = picture_size(self.pane.size() * scale);
        if frames.as_ref().is_none_or(|frames| frames.size != size) {
            *frames = Some(Frames::new(device, shared, size, self.time));
        }
        let Some(frames) = frames else {
            return Vec::new();
        };
        // Short steps: a stall must not throw the smoke across the pane.
        let step = (self.time - frames.stepped_at).clamp(0.0, 0.1);
        let pane = [
            self.pane.left(),
            self.pane.top(),
            self.pane.width().max(1.0),
            self.pane.height().max(1.0),
        ];
        let bytes: Vec<u8> = pane
            .into_iter()
            .chain([self.style, step, self.length, self.time])
            .chain([self.strength, 0.0, 0.0, 0.0])
            .chain(pane.map(|value| value * scale))
            .flat_map(f32::to_le_bytes)
            .collect();
        queue.write_buffer(&frames.uniform, 0, &bytes);
        if self.time != frames.stepped_at {
            frames.stepped_at = self.time;
            let next = 1 - frames.latest;
            let mut pass = begin(encoder, &frames.views[next], true);
            pass.set_pipeline(&shared.advance);
            pass.set_bind_group(0, &frames.read[frames.latest], &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            frames.latest = next;
        }
        if !pending.is_empty() {
            use wgpu::util::DeviceExt;
            let glyphs = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("text trail glyphs"),
                contents: &glyph_bytes(pending),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ink = shared.bind(device, &frames.uniform, &atlas.0);
            let mut pass = begin(encoder, &frames.views[frames.latest], false);
            pass.set_pipeline(&shared.stamp);
            pass.set_bind_group(0, &ink, &[]);
            pass.set_vertex_buffer(0, glyphs.slice(..));
            pass.draw(0..4, 0..pending.len() as u32);
            drop(pass);
            pending.clear();
        }
        Vec::new()
    }

    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let (Some(shared), Ok(trail)) = (resources.get::<Pipelines>(), self.trail.lock()) else {
            return;
        };
        if let Some(frames) = &trail.frames {
            pass.set_pipeline(&shared.show);
            pass.set_bind_group(0, &frames.read[frames.latest], &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    clear: bool,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("text trail"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if clear {
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                } else {
                    wgpu::LoadOp::Load
                },
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f32 = 20.0;

    /// One glyph per letter; `rows[i]` is drawn on row `i`.
    fn screen(rows: &[&str]) -> Vec<TerminalGlyph> {
        rows.iter()
            .enumerate()
            .flat_map(|(row, text)| {
                text.bytes()
                    .enumerate()
                    .filter(|(_, letter)| *letter != b' ')
                    .map(move |(column, letter)| TerminalGlyph {
                        min: [column as f32 * 10.0, row as f32 * ROW + 4.0],
                        size: [8.0, 12.0],
                        uv_min: [u16::from(letter) * 10, 0],
                        uv_max: [u16::from(letter) * 10 + 8, 12],
                        color: [200, 200, 200, 255],
                    })
            })
            .collect()
    }

    #[test]
    fn the_trail_program_is_valid() {
        let source = concat!(
            include_str!("shader_helpers.wgsl"),
            include_str!("text_trails.wgsl")
        );
        let module = wgpu::naga::front::wgsl::parse_str(source).unwrap();
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
        // `glyph_bytes` writes the fields in the order the pipeline reads them.
        assert_eq!(GLYPH_BYTES, 28);
    }

    #[test]
    fn typing_leaves_nothing_and_clearing_leaves_everything() {
        let before = screen(&["$ ls"]);
        assert!(left_behind(&before, &screen(&["$ ls -la"]), ROW).is_empty());
        assert_eq!(left_behind(&before, &[], ROW), before);
    }

    #[test]
    fn scrolling_several_rows_leaves_copies_along_the_way() {
        let before = screen(&["one", "two", "three", "four", "five", "six"]);
        let after = screen(&["four", "five", "six", "seven", "eight", "nine"]);
        assert_eq!(scroll_distance(&before, &after, ROW), -3.0 * ROW);
        let stamps = left_behind(&before, &after, ROW);
        assert_eq!(stamps.len() % 3, 0);
        let gone = stamps.len() / 3;
        // The last copy is the closest to where the text went, and the
        // brightest.
        assert_eq!(stamps[2 * gone].min[1], stamps[0].min[1] - 2.0 * ROW);
        assert!(stamps[2 * gone].color[0] > stamps[0].color[0]);
    }

    #[test]
    fn a_changing_status_line_is_not_a_scroll() {
        let before = screen(&["title", "same", "other", "10%"]);
        let after = screen(&["title", "same", "other", "11%"]);
        assert_eq!(scroll_distance(&before, &after, ROW), 0.0);
        assert_eq!(left_behind(&before, &after, ROW).len(), 1);
    }

    #[test]
    fn a_trail_ends_by_itself_and_a_resize_starts_over() {
        let pane = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut trail = Trail::default();
        assert!(!trail.update(pane, screen(&["hello"]), ROW, 1.0, 2.0));
        assert!(!trail.update(pane, screen(&["hello"]), ROW, 1.1, 2.0));
        assert!(trail.update(pane, screen(&[]), ROW, 1.2, 2.0));
        assert_eq!(trail.pending.len(), 5);
        assert!(trail.update(pane, screen(&[]), ROW, 5.0, 2.0));
        assert!(!trail.update(pane, screen(&[]), ROW, 5.3, 2.0), "faded out");
        assert!(trail.pending.is_empty());
        assert!(!trail.update(pane, screen(&["hello"]), ROW, 5.4, 2.0));
        let wider = pane.expand(10.0);
        assert!(!trail.update(wider, screen(&[]), ROW, 5.5, 2.0));
    }

    #[test]
    fn trail_pictures_stay_small() {
        assert_eq!(picture_size(egui::vec2(800.0, 600.0)), (800, 600));
        let (width, height) = picture_size(egui::vec2(3840.0, 2160.0));
        assert!((width * height) as f32 <= MAX_PIXELS * 1.01);
        assert_eq!(glyph_bytes(&screen(&["ab"])).len(), 2 * GLYPH_BYTES);
    }
}
