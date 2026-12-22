//! ButtonsCLI patch: keeps the last picture of a window drawn on the CPU, so
//! the next frame draws only the regions that changed and copies the rest.

use crate::damage::{Damage, History, Region};
use crate::renderer::{Renderer, ScreenDescriptor};

/// One window's last picture.
pub(crate) struct Retained {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    history: History,
    /// The compositor keeps showing the last frame by itself (Wayland), so an
    /// unchanged frame need not be presented. X11 needs it after an expose.
    may_skip: bool,
    last_frame: web_time::Instant,
}

/// Fills a region with the window's clear color, which a render pass can only
/// do for the whole target.
pub(crate) struct Eraser {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    color: wgpu::Buffer,
}

impl Eraser {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("egui_erase"),
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var<uniform> color: vec4<f32>;
                @vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
                }
                @fragment fn fragment() -> @location(0) vec4<f32> { return color; }"
                    .into(),
            ),
        });
        let color = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("egui_erase_color"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("egui_erase"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview: None,
            cache: None,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("egui_erase"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: color.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            bind_group,
            color,
        }
    }
}

impl Retained {
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        may_skip: bool,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("egui_retained"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            view: texture.create_view(&Default::default()),
            texture,
            history: History::default(),
            may_skip,
            last_frame: web_time::Instant::now(),
        }
    }

    pub(crate) fn forget(&mut self) {
        self.history.forget();
    }

    /// Compares this frame with the last one. `None`: it looks the same and
    /// does not have to be shown.
    pub(crate) fn plan(
        &mut self,
        primitives: &[epaint::ClippedPrimitive],
        textures: &epaint::textures::TexturesDelta,
        screen: &ScreenDescriptor,
        clear_color: [f32; 4],
    ) -> Option<Damage> {
        // Partial updates of the font atlas only add glyphs. Anything else
        // can change pixels behind an unchanged mesh.
        let repainted = textures
            .set
            .iter()
            .any(|(id, delta)| *id != epaint::TextureId::default() || delta.pos.is_none());
        if repainted {
            self.history.forget();
        }
        let damage = self.history.update(
            primitives,
            screen.size_in_pixels,
            screen.pixels_per_point,
            clear_color,
            crate::renderer::callback_key,
        );
        if self.may_skip && damage == Damage::Regions(Vec::new()) {
            // Showing a frame is what normally waits for the display. Keep
            // that pace, or a repaint loop with nothing to show would spin.
            const PACE: std::time::Duration = std::time::Duration::from_millis(16);
            std::thread::sleep(PACE.saturating_sub(self.last_frame.elapsed()));
            self.last_frame = web_time::Instant::now();
            return None;
        }
        self.last_frame = web_time::Instant::now();
        Some(damage)
    }

    /// Draws `damage` into the kept picture and copies all of it to `target`.
    pub(crate) fn draw(
        &self,
        (renderer, eraser): (&Renderer, &Eraser),
        (queue, encoder): (&wgpu::Queue, &mut wgpu::CommandEncoder),
        primitives: &[epaint::ClippedPrimitive],
        screen: &ScreenDescriptor,
        (damage, clear_color): (&Damage, [f32; 4]),
        target: &wgpu::Texture,
    ) {
        let load = match damage {
            Damage::Full => {
                let [r, g, b, a] = clear_color.map(f64::from);
                wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a })
            }
            Damage::Regions(_) => wgpu::LoadOp::Load,
        };
        if *damage != Damage::Regions(Vec::new()) {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui_render_changes"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            match damage {
                Damage::Full => renderer.render(&mut pass, primitives, screen),
                Damage::Regions(regions) => {
                    queue.write_buffer(&eraser.color, 0, bytemuck::cast_slice(&clear_color));
                    let [width, height] = screen.size_in_pixels;
                    for Region {
                        x,
                        y,
                        width: w,
                        height: h,
                    } in regions.iter().copied()
                    {
                        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
                        pass.set_scissor_rect(x, y, w, h);
                        pass.set_pipeline(&eraser.pipeline);
                        pass.set_bind_group(0, &eraser.bind_group, &[]);
                        pass.draw(0..3, 0..1);
                        renderer.render_region(&mut pass, primitives, screen, Some([x, y, w, h]));
                    }
                }
            }
        }
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            target.as_image_copy(),
            self.texture.size(),
        );
    }
}
