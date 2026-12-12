//! A paint callback that reads the backdrop sees what was drawn before it, and nothing after it.

use std::sync::Arc;

use egui_wgpu::{Callback, CallbackResources, CallbackTrait, Renderer, ScreenDescriptor};
use epaint::{
    ClippedPrimitive, Color32, ColorImage, ImageDelta, Mesh, Pos2, Primitive, Rect, TextureId,
    Vec2, textures::TextureOptions,
};

const SIZE: u32 = 8;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Copies the backdrop into its own texture.
struct CopyBackdrop {
    copy: Arc<wgpu::Texture>,
}

impl CallbackTrait for CopyBackdrop {
    fn reads_backdrop(&self) -> bool {
        true
    }

    fn backdrop(
        &self,
        _info: &epaint::PaintCallbackInfo,
        _device: &wgpu::Device,
        egui_encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        _callback_resources: &CallbackResources,
    ) {
        egui_encoder.copy_texture_to_texture(
            target.as_image_copy(),
            self.copy.as_image_copy(),
            target.size(),
        );
    }

    fn paint(
        &self,
        _info: epaint::PaintCallbackInfo,
        _render_pass: &mut wgpu::RenderPass<'static>,
        _callback_resources: &CallbackResources,
    ) {
    }
}

fn rect_mesh(rect: Rect, color: Color32) -> ClippedPrimitive {
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(rect, color);
    ClippedPrimitive {
        clip_rect: Rect::EVERYTHING,
        primitive: Primitive::Mesh(mesh),
    }
}

fn texture(device: &wgpu::Device, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// The color of the pixel at `(x, y)`.
fn pixel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    x: u32,
    y: u32,
) -> [u8; 4] {
    const BYTES_PER_ROW: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(BYTES_PER_ROW * SIZE),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(BYTES_PER_ROW),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |result| {
        result.expect("map the read-back buffer");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll the device");
    let data = buffer
        .slice(..)
        .get_mapped_range()
        .expect("read the buffer");
    let at = (y * BYTES_PER_ROW + x * 4) as usize;
    [data[at], data[at + 1], data[at + 2], data[at + 3]]
}

#[test]
fn backdrop_holds_what_was_drawn_before_the_callback() {
    let config = egui_wgpu::WgpuConfiguration::default();
    let instance = pollster::block_on(config.wgpu_setup.new_instance());
    let render_state = pollster::block_on(egui_wgpu::RenderState::create(
        &config,
        &instance,
        None,
        egui_wgpu::RendererOptions::default(),
    ))
    .expect("a wgpu adapter");
    let device = &render_state.device;
    let queue = &render_state.queue;

    let mut renderer = Renderer::new(device, FORMAT, egui_wgpu::RendererOptions::default());
    renderer.update_texture(
        device,
        queue,
        TextureId::default(),
        &ImageDelta::full(
            ColorImage::filled([1, 1], Color32::WHITE),
            TextureOptions::NEAREST,
        ),
    );

    let target = texture(device, "target");
    let copy = Arc::new(texture(device, "backdrop copy"));
    let half = SIZE as f32 / 2.0;
    let left = Rect::from_min_size(Pos2::ZERO, Vec2::new(half, SIZE as f32));
    let right = left.translate(Vec2::new(half, 0.0));
    let paint_jobs = [
        rect_mesh(left, Color32::RED),
        ClippedPrimitive {
            clip_rect: Rect::EVERYTHING,
            primitive: Primitive::Callback(Callback::new_paint_callback(
                Rect::EVERYTHING,
                CopyBackdrop {
                    copy: Arc::clone(&copy),
                },
            )),
        },
        rect_mesh(right, Color32::BLUE),
    ];
    assert_eq!(Renderer::backdrop_breaks(&paint_jobs), [1]);

    let screen = ScreenDescriptor {
        size_in_pixels: [SIZE, SIZE],
        pixels_per_point: 1.0,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let user_buffers = renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &screen);
    let view = target.create_view(&Default::default());
    for (range, load) in [
        (0..1, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
        (1..3, wgpu::LoadOp::Load),
    ] {
        let at = range.start;
        if at > 0 {
            renderer.backdrop(device, &mut encoder, &target, &paint_jobs, at, &screen);
        }
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render_range(&mut pass, &paint_jobs, range, &screen);
    }
    queue.submit(core::iter::chain(user_buffers, [encoder.finish()]));

    let (x_left, x_right, y) = (1, SIZE - 2, SIZE / 2);
    assert_eq!(pixel(device, queue, &copy, x_left, y), [255, 0, 0, 255]);
    assert_eq!(pixel(device, queue, &copy, x_right, y), [0, 0, 0, 0]);
    assert_eq!(pixel(device, queue, &target, x_left, y), [255, 0, 0, 255]);
    assert_eq!(pixel(device, queue, &target, x_right, y), [0, 0, 255, 255]);
}
