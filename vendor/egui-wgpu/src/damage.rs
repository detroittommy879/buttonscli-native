//! ButtonsCLI patch: finds what changed between two frames, so a machine
//! without a GPU redraws a spinner's few cells and not the whole window.
//!
//! Pure bookkeeping, no wgpu. A wrong "nothing changed here" would leave
//! stale pixels, so anything uncertain counts as changed.

use std::collections::HashMap;

use epaint::{ClippedPrimitive, Primitive, Rect, TextureId, Vertex};

/// More separate regions than this are merged: each one replays the draw list.
const MAX_REGIONS: usize = 6;
/// Above this share of the window, one full redraw is cheaper.
const FULL_REDRAW_SHARE: f32 = 0.6;

/// A region in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    /// The common part; `None` when it is empty.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right > x && bottom > y).then(|| Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    /// Whole pixels touched by `rect` (points), with a pixel to spare for
    /// rounding and anti-aliasing.
    fn covering(rect: Rect, pixels_per_point: f32, size: [u32; 2]) -> Option<Self> {
        if !rect.is_positive() {
            return None;
        }
        let low = |value: f32, limit: u32| {
            ((value * pixels_per_point).floor() - 1.0).clamp(0.0, limit as f32) as u32
        };
        let high = |value: f32, limit: u32| {
            ((value * pixels_per_point).ceil() + 1.0).clamp(0.0, limit as f32) as u32
        };
        let (x, y) = (low(rect.min.x, size[0]), low(rect.min.y, size[1]));
        let (right, bottom) = (high(rect.max.x, size[0]), high(rect.max.y, size[1]));
        (right > x && bottom > y).then(|| Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Damage {
    Full,
    /// Only these regions changed; empty when the frame looks the same.
    Regions(Vec<Region>),
}

enum Content {
    Mesh {
        texture_id: TextureId,
        indices: Vec<u32>,
        vertices: Vec<Vertex>,
    },
    Callback {
        rect: Rect,
        key: Option<u64>,
    },
}

struct Drawn {
    clip_rect: Rect,
    content: Content,
}

/// The draw list a retained picture was made from.
#[derive(Default)]
pub struct History {
    drawn: Option<Vec<Drawn>>,
    size: [u32; 2],
    pixels_per_point: f32,
    clear_color: [f32; 4],
}

impl History {
    /// The retained picture is gone or stale: the next frame is drawn fully.
    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// What `primitives` changes compared with the last call, and remembers
    /// them. `callback_key` names what a paint callback will draw; `None`
    /// means it may differ every time.
    pub fn update(
        &mut self,
        primitives: &[ClippedPrimitive],
        size: [u32; 2],
        pixels_per_point: f32,
        clear_color: [f32; 4],
        callback_key: impl Fn(&epaint::PaintCallback) -> Option<u64>,
    ) -> Damage {
        let comparable = self.size == size
            && self.pixels_per_point == pixels_per_point
            && self.clear_color == clear_color;
        let old = self.drawn.take().filter(|_| comparable);
        (self.size, self.pixels_per_point, self.clear_color) = (size, pixels_per_point, clear_color);

        let mut changed = Vec::new();
        let known = old.is_some();
        let mut old = old.unwrap_or_default();
        // Windows and popups add or remove primitives in the middle: line the
        // unchanged ends up and treat what is between them as redrawn.
        let (head, tail) = if old.len() == primitives.len() {
            (old.len(), 0)
        } else {
            let head = old
                .iter()
                .zip(primitives)
                .take_while(|(old, new)| old.is_like(new))
                .count();
            let most = old.len().min(primitives.len()) - head;
            let tail = old
                .iter()
                .rev()
                .zip(primitives.iter().rev())
                .take(most)
                .take_while(|(old, new)| old.is_like(new))
                .count();
            (head, tail)
        };
        let old_tail = old.split_off(old.len() - tail);
        for removed in old.drain(head..) {
            changed.push(removed.bounds());
        }
        let new_middle = head..primitives.len() - tail;
        let mut old = old.into_iter().chain(old_tail);
        let mut drawn = Vec::with_capacity(primitives.len());
        for (index, new) in primitives.iter().enumerate() {
            let previous = if new_middle.contains(&index) {
                None
            } else {
                old.next()
            };
            let next = Drawn::update(previous, new, &callback_key, &mut changed);
            drawn.push(next);
        }
        self.drawn = Some(drawn);
        if known {
            regions(&changed, pixels_per_point, size)
        } else {
            Damage::Full
        }
    }
}

fn regions(changed: &[Rect], pixels_per_point: f32, size: [u32; 2]) -> Damage {
    let mut regions: Vec<Region> = Vec::new();
    for rect in changed {
        let Some(mut region) = Region::covering(*rect, pixels_per_point, size) else {
            continue;
        };
        // Take in every region that is cheaper to draw together.
        while let Some(index) = regions.iter().position(|other| {
            region.union(*other).area() <= (region.area() + other.area()) * 5 / 4
        }) {
            region = region.union(regions.swap_remove(index));
        }
        regions.push(region);
        while regions.len() > MAX_REGIONS {
            merge_closest(&mut regions);
        }
    }
    let total: u64 = regions.iter().map(|region| region.area()).sum();
    let window = u64::from(size[0]) * u64::from(size[1]);
    if total as f32 > window as f32 * FULL_REDRAW_SHARE {
        Damage::Full
    } else {
        // Regions must not overlap: translucent shapes would blend twice.
        while let Some((a, b)) = overlapping(&regions) {
            let merged = regions[a].union(regions[b]);
            regions.swap_remove(b);
            regions[a] = merged;
        }
        Damage::Regions(regions)
    }
}

fn overlapping(regions: &[Region]) -> Option<(usize, usize)> {
    (0..regions.len())
        .flat_map(|a| (a + 1..regions.len()).map(move |b| (a, b)))
        .find(|(a, b)| regions[*a].intersect(regions[*b]).is_some())
}

/// Joins the pair that adds the fewest pixels.
fn merge_closest(regions: &mut Vec<Region>) {
    let pair = (0..regions.len())
        .flat_map(|a| (a + 1..regions.len()).map(move |b| (a, b)))
        .min_by_key(|(a, b)| {
            let (a, b) = (regions[*a], regions[*b]);
            a.union(b).area() as i64 - a.area() as i64 - b.area() as i64
        });
    if let Some((a, b)) = pair {
        let merged = regions[a].union(regions[b]);
        regions.swap_remove(b);
        regions[a] = merged;
    }
}

impl Drawn {
    /// Same kind of primitive in the same place in the draw list.
    fn is_like(&self, new: &ClippedPrimitive) -> bool {
        self.clip_rect == new.clip_rect
            && match (&self.content, &new.primitive) {
                (Content::Mesh { texture_id, .. }, Primitive::Mesh(mesh)) => {
                    *texture_id == mesh.texture_id
                }
                (Content::Callback { rect, .. }, Primitive::Callback(callback)) => {
                    *rect == callback.rect
                }
                _ => false,
            }
    }

    fn bounds(&self) -> Rect {
        match &self.content {
            Content::Mesh { vertices, .. } => vertex_bounds(vertices),
            Content::Callback { rect, .. } => *rect,
        }
        .intersect(self.clip_rect)
    }

    /// `new` as history, reusing `previous` where it did not change. Pushes
    /// what differs to `changed`.
    fn update(
        previous: Option<Self>,
        new: &ClippedPrimitive,
        callback_key: &impl Fn(&epaint::PaintCallback) -> Option<u64>,
        changed: &mut Vec<Rect>,
    ) -> Self {
        let similar = previous.as_ref().is_some_and(|old| old.is_like(new));
        if let Some(old) = previous.as_ref().filter(|_| !similar) {
            changed.push(old.bounds());
        }
        let previous = previous.filter(|_| similar);
        let content = match &new.primitive {
            Primitive::Mesh(mesh) => {
                if let Some(Self {
                    clip_rect,
                    content:
                        Content::Mesh {
                            texture_id,
                            mut indices,
                            mut vertices,
                        },
                }) = previous
                {
                    if indices != mesh.indices || !same_vertices(&vertices, &mesh.vertices) {
                        mesh_changes(
                            (&indices, &vertices),
                            (&mesh.indices, &mesh.vertices),
                            clip_rect,
                            changed,
                        );
                        indices.clone_from(&mesh.indices);
                        vertices.clone_from(&mesh.vertices);
                    }
                    Content::Mesh {
                        texture_id,
                        indices,
                        vertices,
                    }
                } else {
                    changed.push(vertex_bounds(&mesh.vertices).intersect(new.clip_rect));
                    Content::Mesh {
                        texture_id: mesh.texture_id,
                        indices: mesh.indices.clone(),
                        vertices: mesh.vertices.clone(),
                    }
                }
            }
            Primitive::Callback(callback) => {
                let key = callback_key(callback);
                let same = key.is_some()
                    && matches!(
                        &previous,
                        Some(Self { content: Content::Callback { key: old, .. }, .. })
                            if *old == key
                    );
                if !same {
                    changed.push(callback.rect.intersect(new.clip_rect));
                }
                Content::Callback {
                    rect: callback.rect,
                    key,
                }
            }
        };
        Self {
            clip_rect: new.clip_rect,
            content,
        }
    }
}

fn same_vertices(a: &[Vertex], b: &[Vertex]) -> bool {
    // Bytes, so NaN equals itself.
    bytemuck::cast_slice::<_, u8>(a) == bytemuck::cast_slice::<_, u8>(b)
}

fn vertex_bounds(vertices: &[Vertex]) -> Rect {
    let mut bounds = Rect::NOTHING;
    for vertex in vertices {
        bounds.extend_with(vertex.pos);
    }
    bounds
}

type Triangle = [[u32; 5]; 3];

fn triangle((indices, vertices): (&[u32], &[Vertex]), number: usize) -> Triangle {
    [0, 1, 2].map(|corner| {
        indices
            .get(number * 3 + corner)
            .and_then(|index| vertices.get(*index as usize))
            .map_or([0; 5], |vertex| bytemuck::cast(*vertex))
    })
}

fn triangle_bounds(triangle: &Triangle) -> Rect {
    let mut bounds = Rect::NOTHING;
    for corner in triangle {
        bounds.extend_with(epaint::pos2(
            f32::from_bits(corner[0]),
            f32::from_bits(corner[1]),
        ));
    }
    bounds
}

/// The triangles that only one of two meshes has. A terminal pane is a single
/// mesh, so this is what narrows a change down to a few cells.
fn mesh_changes(
    old: (&[u32], &[Vertex]),
    new: (&[u32], &[Vertex]),
    clip_rect: Rect,
    changed: &mut Vec<Rect>,
) {
    let (old_count, new_count) = (old.0.len() / 3, new.0.len() / 3);
    let least = old_count.min(new_count);
    let head = (0..least)
        .take_while(|number| triangle(old, *number) == triangle(new, *number))
        .count();
    let tail = (0..least - head)
        .take_while(|number| {
            triangle(old, old_count - 1 - number) == triangle(new, new_count - 1 - number)
        })
        .count();
    let old: Vec<_> = (head..old_count - tail).map(|n| triangle(old, n)).collect();
    let new: Vec<_> = (head..new_count - tail).map(|n| triangle(new, n)).collect();

    // Triangles in both lists are unchanged, as long as they are still drawn
    // in the same order.
    let mut available: HashMap<&Triangle, usize> = HashMap::new();
    for triangle in &old {
        *available.entry(triangle).or_default() += 1;
    }
    let mut kept_new = Vec::with_capacity(new.len());
    let mut kept_counts: HashMap<&Triangle, usize> = HashMap::new();
    let mut found = Vec::new();
    for triangle in &new {
        match available.get_mut(triangle) {
            Some(count) if *count > 0 => {
                *count -= 1;
                *kept_counts.entry(triangle).or_default() += 1;
                kept_new.push(triangle);
            }
            _ => found.push(triangle_bounds(triangle)),
        }
    }
    let mut kept_old = Vec::with_capacity(kept_new.len());
    for triangle in &old {
        match kept_counts.get_mut(triangle) {
            Some(count) if *count > 0 => {
                *count -= 1;
                kept_old.push(triangle);
            }
            _ => found.push(triangle_bounds(triangle)),
        }
    }
    if kept_old != kept_new {
        found.clear();
        let all = old.iter().chain(&new).map(triangle_bounds);
        found.push(all.fold(Rect::NOTHING, Rect::union));
    }
    // Neighbouring triangles (the two halves of a glyph, a run of text) first
    // join up here, which keeps the region merging above short.
    let mut open: Option<Rect> = None;
    for rect in found {
        let rect = rect.intersect(clip_rect);
        if !rect.is_positive() {
            continue;
        }
        open = Some(match open {
            Some(last) if last.expand(2.0).intersects(rect) => last.union(rect),
            Some(last) => {
                changed.push(last);
                rect
            }
            None => rect,
        });
    }
    changed.extend(open);
}

#[cfg(test)]
mod tests {
    use super::*;
    use epaint::{pos2, vec2, Color32, Mesh};

    const SIZE: [u32; 2] = [1000, 800];

    fn window() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0))
    }

    /// A pane of 10x20 cells, colored by `color(column, row)`.
    fn pane(color: impl Fn(usize, usize) -> Option<Color32>) -> ClippedPrimitive {
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(window(), Color32::BLACK);
        for row in 0..40 {
            for column in 0..100 {
                if let Some(color) = color(column, row) {
                    mesh.add_colored_rect(cell(column, row), color);
                }
            }
        }
        ClippedPrimitive {
            clip_rect: window(),
            primitive: Primitive::Mesh(mesh),
        }
    }

    fn cell(column: usize, row: usize) -> Rect {
        Rect::from_min_size(
            pos2(column as f32 * 10.0, row as f32 * 20.0),
            vec2(10.0, 20.0),
        )
    }

    fn damage(history: &mut History, primitives: &[ClippedPrimitive]) -> Damage {
        history.update(primitives, SIZE, 1.0, [0.0; 4], |_| None)
    }

    fn covers(damage: &Damage, rect: Rect) -> bool {
        match damage {
            Damage::Full => true,
            Damage::Regions(regions) => regions.iter().any(|region| {
                region.x as f32 <= rect.min.x
                    && region.y as f32 <= rect.min.y
                    && (region.x + region.width) as f32 >= rect.max.x
                    && (region.y + region.height) as f32 >= rect.max.y
            }),
        }
    }

    fn pixels(damage: &Damage) -> u64 {
        match damage {
            Damage::Full => u64::from(SIZE[0] * SIZE[1]),
            Damage::Regions(regions) => regions.iter().map(|region| region.area()).sum(),
        }
    }

    #[test]
    fn first_frame_and_resizes_are_full_and_a_repeat_is_nothing() {
        let mut history = History::default();
        let frame = [pane(|_, _| Some(Color32::RED))];
        assert_eq!(damage(&mut history, &frame), Damage::Full);
        assert_eq!(damage(&mut history, &frame), Damage::Regions(vec![]));
        let resized = history.update(&frame, [900, 800], 1.0, [0.0; 4], |_| None);
        assert_eq!(resized, Damage::Full);
        let zoomed = history.update(&frame, [900, 800], 2.0, [0.0; 4], |_| None);
        assert_eq!(zoomed, Damage::Full);
        let cleared = history.update(&frame, [900, 800], 2.0, [1.0; 4], |_| None);
        assert_eq!(cleared, Damage::Full);
        history.forget();
        let forgotten = history.update(&frame, [900, 800], 2.0, [1.0; 4], |_| None);
        assert_eq!(forgotten, Damage::Full);
    }

    #[test]
    fn a_spinner_only_damages_its_own_cells() {
        let mut history = History::default();
        let text = |column: usize, row: usize| {
            ((column + row) % 3 != 0).then_some(Color32::GRAY)
        };
        damage(&mut history, &[pane(text)]);
        // One cell changes color near the top, one appears near the bottom,
        // which also shifts every later vertex index.
        let changed = damage(
            &mut history,
            &[pane(|column, row| match (column, row) {
                (4, 1) => Some(Color32::RED),
                (60, 30) => Some(Color32::GREEN),
                _ => text(column, row),
            })],
        );
        assert!(covers(&changed, cell(4, 1)), "{changed:?}");
        assert!(covers(&changed, cell(60, 30)), "{changed:?}");
        assert!(pixels(&changed) < 1200, "{changed:?}");
        // Back again: the removed cell must be cleaned up too.
        let restored = damage(&mut history, &[pane(text)]);
        assert!(covers(&restored, cell(4, 1)), "{restored:?}");
        assert!(covers(&restored, cell(60, 30)), "{restored:?}");
        assert!(pixels(&restored) < 1200, "{restored:?}");
    }

    #[test]
    fn swapped_drawing_order_is_a_change() {
        let mut history = History::default();
        let overlap = |first: Color32, second: Color32| {
            let mut mesh = Mesh::default();
            mesh.add_colored_rect(cell(5, 5), first);
            mesh.add_colored_rect(cell(5, 5), second);
            ClippedPrimitive {
                clip_rect: window(),
                primitive: Primitive::Mesh(mesh),
            }
        };
        damage(&mut history, &[overlap(Color32::RED, Color32::BLUE)]);
        let swapped = damage(&mut history, &[overlap(Color32::BLUE, Color32::RED)]);
        assert!(covers(&swapped, cell(5, 5)), "{swapped:?}");
    }

    #[test]
    fn popups_damage_where_they_open_and_close() {
        let mut history = History::default();
        let base = || pane(|_, _| Some(Color32::GRAY));
        let popup = || {
            let mut mesh = Mesh::default();
            mesh.add_colored_rect(cell(20, 10), Color32::WHITE);
            ClippedPrimitive {
                clip_rect: Rect::from_min_size(pos2(190.0, 190.0), vec2(50.0, 50.0)),
                primitive: Primitive::Mesh(mesh),
            }
        };
        damage(&mut history, &[base()]);
        for frame in [vec![base(), popup()], vec![base()], vec![popup(), base()]] {
            let changed = damage(&mut history, &frame);
            assert!(covers(&changed, cell(20, 10)), "{changed:?}");
            assert!(pixels(&changed) < 1000, "{changed:?}");
        }
    }

    #[test]
    fn callbacks_are_redrawn_unless_their_key_repeats() {
        let mut history = History::default();
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
        let frame = [
            pane(|_, _| None),
            ClippedPrimitive {
                clip_rect: window(),
                primitive: Primitive::Callback(epaint::PaintCallback {
                    rect,
                    callback: std::sync::Arc::new(()),
                }),
            },
        ];
        let mut update = |key| history.update(&frame, SIZE, 1.0, [0.0; 4], |_| key);
        assert_eq!(update(Some(1)), Damage::Full);
        assert_eq!(update(Some(1)), Damage::Regions(vec![]));
        for key in [Some(2), None, None] {
            let changed = update(key);
            assert!(covers(&changed, rect), "{key:?} {changed:?}");
            assert_ne!(changed, Damage::Full);
        }
    }

    #[test]
    fn many_changes_stay_few_separate_regions_and_a_flood_is_full() {
        let mut history = History::default();
        damage(&mut history, &[pane(|_, _| None)]);
        let scattered = damage(
            &mut history,
            &[pane(|column, row| {
                (column % 20 == 0 && row % 9 == 0).then_some(Color32::RED)
            })],
        );
        for (column, row) in [(0, 0), (20, 9), (40, 18), (80, 36)] {
            assert!(covers(&scattered, cell(column, row)), "{scattered:?}");
        }
        if let Damage::Regions(regions) = &scattered {
            assert!(regions.len() <= MAX_REGIONS);
            assert_eq!(overlapping(regions), None);
        }
        let flood = damage(&mut history, &[pane(|_, _| Some(Color32::BLUE))]);
        assert_eq!(flood, Damage::Full);
    }
}
