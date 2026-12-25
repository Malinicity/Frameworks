//! The pixels Godot drew of a widget, shown under the outlines of the picture: a texture over
//! the canvas, and black where the stretch of the project leaves the window empty.

use super::mapping::Mapping;
use crate::studio::Message;
use builder::{PreviewPixels, Screen};
use iced::mouse::Cursor;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, Size};
use std::sync::Arc;

/// The window and the canvas in the room of the widget, each as left, top, width and height in
/// parts of that room.
fn parts(screen: Screen, room: Size) -> [f32; 8] {
    let mapping = Mapping::new(screen, room);
    let [window, canvas] = [mapping.window(), mapping.whole()].map(|held| {
        [
            held.x / room.width,
            held.y / room.height,
            held.width / room.width,
            held.height / room.height,
        ]
    });
    let [a, b, c, d] = window;
    let [e, f, g, h] = canvas;
    [a, b, c, d, e, f, g, h]
}

const SHADER: &str = "
struct Parts { window: vec4<f32>, canvas: vec4<f32> }
@group(0) @binding(0) var<uniform> parts: Parts;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothed: sampler;

struct Out { @builtin(position) position: vec4<f32>, @location(0) at: vec2<f32> }

@vertex
fn corner(@builtin(vertex_index) index: u32) -> Out {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Out;
    out.position = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.at = at;
    return out;
}

@fragment
fn shade(in: Out) -> @location(0) vec4<f32> {
    let uv = (in.at - parts.canvas.xy) / parts.canvas.zw;
    let color = textureSample(picture, smoothed, uv);
    let low = parts.window.xy;
    let high = parts.window.xy + parts.window.zw;
    if (any(in.at < low) || any(in.at > high)) {
        discard;
    }
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(color.rgb, 1.0);
}
";

/// The bytes of the two rectangles in the uniform.
const UNIFORM: u64 = 32;

/// What is on the device for the picture that was last shown.
struct Uploaded {
    data: Arc<[u8]>,
    bound: wgpu::BindGroup,
}

pub(super) struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    parts: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Samples are decoded when the target encodes what is written to it.
    texels: wgpu::TextureFormat,
    held: Option<Uploaded>,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("widget pixels"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("widget pixels"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("corner"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("shade"),
                targets: &[Some(format.into())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let parts = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("widget pixels parts"),
            size: UNIFORM,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let texels = if format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        Self {
            pipeline,
            parts,
            sampler,
            texels,
            held: None,
        }
    }
}

impl Pipeline {
    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, held: &PreviewPixels) -> Uploaded {
        let size = wgpu::Extent3d {
            width: held.width,
            height: held.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("widget pixels"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.texels,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(held.width.saturating_mul(4)),
            rows_per_image: None,
        };
        queue.write_texture(texture.as_image_copy(), &held.data, layout, size);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("widget pixels"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.parts.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Uploaded {
            data: Arc::clone(&held.data),
            bound,
        }
    }
}

/// The picture to draw in the room of the widget.
#[derive(Debug)]
pub(super) struct Primitive {
    pixels: PreviewPixels,
    screen: Screen,
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        let parts = parts(self.screen, bounds.size());
        let bytes: Vec<u8> = parts.iter().flat_map(|part| part.to_le_bytes()).collect();
        queue.write_buffer(&pipeline.parts, 0, &bytes);
        let shown = pipeline.held.as_ref();
        if shown.is_some_and(|held| Arc::ptr_eq(&held.data, &self.pixels.data)) {
            return;
        }
        // A device that cannot hold it shows none rather than the one before.
        let most = device.limits().max_texture_dimension_2d;
        let fits = self.pixels.width.max(self.pixels.height) <= most;
        pipeline.held = fits.then(|| pipeline.upload(device, queue, &self.pixels));
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(held) = &pipeline.held {
            render_pass.set_pipeline(&pipeline.pipeline);
            render_pass.set_bind_group(0, &held.bound, &[]);
            render_pass.draw(0..3, 0..1);
        }
        true
    }
}

/// The program of the widget that draws the pixels.
pub(super) struct Drawn {
    pub screen: Screen,
    pub pixels: PreviewPixels,
}

impl shader::Program<Message> for Drawn {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _state: &(), _cursor: Cursor, _bounds: Rectangle) -> Primitive {
        Primitive {
            pixels: self.pixels.clone(),
            screen: self.screen,
        }
    }
}

#[cfg(test)]
mod tests;
