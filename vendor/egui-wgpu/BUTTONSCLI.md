# ButtonsCLI changes to egui-wgpu 0.31.1

Upstream redraws the whole window for every frame. Without a GPU (llvmpipe,
lavapipe, WARP) that made one spinner cost as much as a full-screen video.

When the adapter is a CPU, the painter keeps the last picture of each window,
finds the regions that changed, draws only those and copies the picture to the
screen. Machines with a GPU use the upstream path unchanged.

- `src/damage.rs` (new): compares two draw lists; no wgpu, unit tested.
- `src/retained.rs` (new): the kept picture and the partial render pass.
- `src/winit.rs`: `Painter` uses them (`accepts_copies`).
- `src/renderer.rs`: `render_region`, `CallbackTrait::picture_key`, and
  `FontAtlas` in `callback_resources` (text trails draw egui's glyphs).

`BUTTONSCLI_FULL_REDRAW=1` turns it off, to compare pictures or timing.
Everything else is the crates.io source. Tests:
`cargo test --locked -p egui-wgpu --lib`.
