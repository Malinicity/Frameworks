//! The pixels on a real device: the picture lands in the canvas of the window, upright and with
//! its own colors, black fills the rest of the window and nothing is drawn around it.

use super::{Pipeline, Primitive};
use builder::{PreviewPixels, Screen, ViewSize};
use iced::wgpu;
use iced::widget::shader::{Pipeline as _, Primitive as _, Viewport};
use iced::{Rectangle, Size};
use std::error::Error;

/// The room of the widget: the window of the test leaves eight pixels round it.
const ROOM: u32 = 64;
const ROW: u32 = 256;

/// What a room of `ROOM` pixels a side shows of `primitive`, a row of `ROW` bytes each.
fn rendered(primitive: &Primitive) -> Result<Vec<u8>, Box<dyn Error>> {
    let instance = wgpu::Instance::default();
    let adapter = iced::futures::executor::block_on(
        instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
    )?;
    let (device, queue) = iced::futures::executor::block_on(
        adapter.request_device(&wgpu::DeviceDescriptor::default()),
    )?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut pipeline = Pipeline::new(&device, &queue, format);
    let room = ROOM as f32;
    let bounds = Rectangle::new(iced::Point::ORIGIN, Size::new(room, room));
    let viewport = Viewport::with_physical_size(Size::new(ROOM, ROOM), 1.0);
    primitive.prepare(&mut pipeline, &device, &queue, &bounds, &viewport);
    let size = wgpu::Extent3d {
        width: ROOM,
        height: ROOM,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(ROW * ROOM),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        assert!(primitive.draw(&pipeline, &mut pass));
    }
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(ROW),
        rows_per_image: None,
    };
    let into = wgpu::TexelCopyBufferInfo {
        buffer: &read,
        layout,
    };
    encoder.copy_texture_to_buffer(target.as_image_copy(), into, size);
    queue.submit([encoder.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let held = read.slice(..).get_mapped_range().to_vec();
    Ok(held)
}

fn at(held: &[u8], x: u32, y: u32) -> Vec<u8> {
    let first = (y * ROW + x * 4) as usize;
    held.iter().skip(first).take(4).copied().collect()
}

#[test]
fn the_picture_fills_the_canvas_of_the_window_and_the_bars_are_black() -> Result<(), Box<dyn Error>>
{
    // A square window whose canvas leaves a quarter of it above and another below.
    let window = ViewSize {
        width: 48,
        height: 48,
    };
    let screen = Screen {
        canvas: [48.0, 24.0],
        offset: [0.0, 12.0],
        ..Screen::plain(window)
    };
    // Two rows: a color between black and white above, to tell it is not converted, and blue.
    let pixels = PreviewPixels {
        width: 1,
        height: 2,
        data: [128, 64, 0, 255, 0, 0, 255, 255].into(),
    };
    let held = rendered(&Primitive { pixels, screen })?;
    assert_eq!(at(&held, 32, 22), [128, 64, 0, 255]);
    assert_eq!(at(&held, 32, 42), [0, 0, 255, 255]);
    assert_eq!(at(&held, 32, 12), [0, 0, 0, 255]);
    assert_eq!(at(&held, 32, 52), [0, 0, 0, 255]);
    assert_eq!(at(&held, 2, 2), [255, 255, 255, 255]);
    Ok(())
}
