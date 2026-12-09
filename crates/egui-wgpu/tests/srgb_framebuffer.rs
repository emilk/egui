//! Regression test for rendering premultiplied colors into an sRGB target.
//!
//! The test is skipped when no wgpu adapter is available, which is the case on
//! most CI machines (any GPU, including a software rasterizer, will do).

#![cfg(not(target_arch = "wasm32"))]

use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use epaint::{ClippedPrimitive, Color32, Mesh, Primitive, Rect, TextureId, Vertex, pos2, vec2};

const SIZE: u32 = 32;

const SCREEN: ScreenDescriptor = ScreenDescriptor {
    size_in_pixels: [SIZE, SIZE],
    pixels_per_point: 1.0,
};

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
        flags: wgpu::InstanceFlags::from_build_config(),
        backend_options: wgpu::BackendOptions::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("egui-wgpu test device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::downlevel_defaults(),
        ..Default::default()
    }))
    .ok()?;
    Some((device, queue))
}

/// A quad covering the whole target, tinted `color`.
fn quad(texture_id: TextureId, color: Color32) -> Mesh {
    // Cyclic order (top-left, top-right, bottom-right, bottom-left) so the
    // fan triangulation covers the whole quad.
    Mesh {
        indices: vec![0, 1, 2, 0, 2, 3],
        vertices: [
            pos2(0.0, 0.0),
            pos2(SIZE as f32, 0.0),
            pos2(SIZE as f32, SIZE as f32),
            pos2(0.0, SIZE as f32),
        ]
        .map(|pos| Vertex {
            pos,
            uv: pos2(0.5, 0.5),
            color,
        })
        .to_vec(),
        texture_id,
    }
}

fn clipped(mesh: Mesh) -> ClippedPrimitive {
    ClippedPrimitive {
        clip_rect: Rect::from_min_size(Default::default(), vec2(SIZE as f32, SIZE as f32)),
        primitive: Primitive::Mesh(mesh),
    }
}

/// Render a single quad into an offscreen texture of `format` and return the center pixel.
fn render_center_pixel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    setup: impl FnOnce(&mut Renderer) -> TextureId,
    make_mesh: impl FnOnce(TextureId) -> Mesh,
) -> [u8; 4] {
    let mut renderer = Renderer::new(device, format, RendererOptions::PREDICTABLE);
    let texture_id = setup(&mut renderer);
    let paint_jobs = [clipped(make_mesh(texture_id))];

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &SCREEN);

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());

    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("test pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.render(&mut pass.forget_lifetime(), &paint_jobs, &SCREEN);
    }

    let padded_bytes_per_row =
        SIZE.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(padded_bytes_per_row) * u64::from(SIZE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("waiting for the map should succeed");
    receiver
        .recv()
        .expect("the map callback should run")
        .expect("the buffer should map");

    let data = buffer.get_mapped_range(..).expect("mapped range");
    let x = SIZE as usize / 2;
    let y = SIZE as usize / 2;
    let offset = y * padded_bytes_per_row as usize + x * 4;
    let pixel = [
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ];
    drop(data);
    buffer.unmap();
    pixel
}

/// A half-transparent white quad must stay half-transparent white when rendered
/// into an sRGB target, where blending happens in linear space.
#[test]
fn premultiplied_color_on_srgb_target() {
    let Some((device, queue)) = gpu() else {
        // No GPU here (e.g. on CI): nothing to render on.
        return;
    };

    // 50% white, premultiplied in gamma space: rgb == alpha == 0.5.
    let color = Color32::from_rgba_premultiplied(128, 128, 128, 128);

    let pixel = render_center_pixel(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        |renderer| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("1x1 white"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                texture.as_image_copy(),
                &[255, 255, 255, 255],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            renderer.register_native_texture(&device, &view, wgpu::FilterMode::Linear)
        },
        |texture_id| quad(texture_id, color),
    );

    // The target blends linear values and stores them sRGB encoded, so the
    // premultiplied gamma color has to be unpremultiplied before the linear
    // conversion: sRGB_encode(0.5) * 255 == 188. Converting the premultiplied
    // value directly would store 128 instead.
    let expected = 188;
    for (channel, name) in [(0, "red"), (1, "green"), (2, "blue")] {
        let actual = i32::from(pixel[channel]);
        assert!(
            (actual - expected).abs() <= 2,
            "{name} was {actual}, expected about {expected} (pixel {pixel:?})"
        );
    }
    assert_eq!(pixel[3], 128, "alpha must not be gamma converted");
}
