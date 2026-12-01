use std::error::Error;
use std::sync::Arc;

use dartel_font::Typeface;
use egui::{ClippedPrimitive, FontData, FontDefinitions, FontFamily, TexturesDelta};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use winit::window::Window;

use crate::gpu::Link;

pub(crate) fn definitions([proportional, monospace]: [Vec<Typeface>; 2]) -> FontDefinitions {
    let mut definitions = FontDefinitions::empty();
    for (family, faces) in [
        (FontFamily::Proportional, proportional),
        (FontFamily::Monospace, monospace),
    ] {
        let names = faces
            .into_iter()
            .enumerate()
            .map(|(position, face)| {
                let name = format!("{family:?} {position}");
                definitions.font_data.insert(
                    name.clone(),
                    Arc::new(FontData::from_blob(face.data, face.index)),
                );
                name
            })
            .collect();
        definitions.families.insert(family, names);
    }
    definitions
}

pub struct Form {
    link: Link,
    renderer: Renderer,
}

impl Form {
    pub fn new(window: Arc<Window>) -> Result<Form, Box<dyn Error>> {
        let link = Link::new(window)?;
        let renderer = Renderer::new(&link.device, link.config.format, RendererOptions::default());
        Ok(Form { link, renderer })
    }

    #[must_use]
    pub fn max_texture_side(&self) -> usize {
        self.link.device.limits().max_texture_dimension_2d as usize
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.link.config.width = width.max(1);
        self.link.config.height = height.max(1);
        self.link
            .surface
            .configure(&self.link.device, &self.link.config);
    }

    pub fn draw(
        &mut self,
        textures: &mut TexturesDelta,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
    ) -> bool {
        for (id, deltas) in textures.set.drain() {
            for delta in &deltas {
                self.renderer
                    .update_texture(&self.link.device, &self.link.queue, id, delta);
            }
        }
        let drawn = self.present(primitives, pixels_per_point);
        for id in textures.free.drain() {
            self.renderer.free_texture(&id);
        }
        drawn
    }

    fn present(&mut self, primitives: &[ClippedPrimitive], pixels_per_point: f32) -> bool {
        let Link {
            surface,
            device,
            queue,
            config,
        } = &self.link;
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(device, config);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return true,
        };
        let screen = ScreenDescriptor {
            size_in_pixels: [config.width, config.height],
            pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let commands =
            self.renderer
                .update_buffers(device, queue, &mut encoder, primitives, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &frame
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default()),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, primitives, &screen);
        }
        queue.submit(commands.into_iter().chain([encoder.finish()]));
        queue.present(frame);
        true
    }
}
