//! Rendering tests for `egui_wgpu` that need a real wgpu adapter.
//!
//! They are skipped when no adapter is available, which is the case on most
//! CI machines (any GPU, including a software rasterizer, will do).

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

/// A quad covering the whole target, sampling `uv` everywhere.
fn quad(texture_id: TextureId, uv: [f32; 2]) -> Mesh {
    let uv = pos2(uv[0], uv[1]);
    // Cyclic order (top-left, top-right, bottom-right, bottom-left) so the
    // fan triangulation covers the whole quad.
    Mesh {
        indices: vec![0, 1, 2, 0, 2, 3],
        vertices: vec![
            Vertex {
                pos: pos2(0.0, 0.0),
                uv,
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(SIZE as f32, 0.0),
                uv,
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(SIZE as f32, SIZE as f32),
                uv,
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(0.0, SIZE as f32),
                uv,
                color: Color32::WHITE,
            },
        ],
        texture_id,
    }
}

fn clipped(mesh: Mesh) -> ClippedPrimitive {
    ClippedPrimitive {
        clip_rect: Rect::from_min_size(Default::default(), vec2(SIZE as f32, SIZE as f32)),
        primitive: Primitive::Mesh(mesh),
    }
}

/// Render `paint_jobs` into an offscreen texture and return the center pixel.
fn render_center_pixel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    options: RendererOptions,
    setup: impl FnOnce(&mut Renderer),
    paint_jobs: &[ClippedPrimitive],
) -> [u8; 4] {
    let mut renderer = Renderer::new(device, wgpu::TextureFormat::Rgba8Unorm, options);
    setup(&mut renderer);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.update_buffers(device, queue, &mut encoder, paint_jobs, &SCREEN);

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
        format: wgpu::TextureFormat::Rgba8Unorm,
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
        renderer.render(&mut pass.forget_lifetime(), paint_jobs, &SCREEN);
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

/// A 2x2 texture with a red top row and a blue bottom row, sampled with
/// `u = repeat`, `v = clamp-to-edge` at `v = 1.25` (past the bottom edge).
fn asymmetric_wrap_pixel(device: &wgpu::Device, queue: &wgpu::Queue, predictable: bool) -> [u8; 4] {
    native_pixel(device, queue, [0.25, 1.25], predictable)
}

fn native_pixel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    uv: [f32; 2],
    predictable: bool,
) -> [u8; 4] {
    let options = RendererOptions {
        predictable_texture_filtering: predictable,
        dithering: false,
        ..RendererOptions::PREDICTABLE
    };
    render_center_pixel(
        device,
        queue,
        options,
        |renderer| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("2x2"),
                size: wgpu::Extent3d {
                    width: 2,
                    height: 2,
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
                // Top row red, bottom row blue.
                &[
                    255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255,
                ],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(8),
                    rows_per_image: Some(2),
                },
                wgpu::Extent3d {
                    width: 2,
                    height: 2,
                    depth_or_array_layers: 1,
                },
            );
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            renderer.register_native_texture_with_sampler_options(
                device,
                &view,
                wgpu::SamplerDescriptor {
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    address_mode_u: wgpu::AddressMode::Repeat,
                    address_mode_v: wgpu::AddressMode::ClampToEdge,
                    ..Default::default()
                },
            );
        },
        &[clipped(quad(TextureId::User(0), uv))],
    )
}

/// Software (predictable) filtering must use the same per-axis wrap modes as
/// the sampler it replaces.
#[test]
fn manual_filtering_uses_per_axis_wrap_modes() {
    let Some((device, queue)) = gpu() else {
        // No GPU here (e.g. on CI): nothing to render on.
        return;
    };

    let hardware = asymmetric_wrap_pixel(&device, &queue, false);
    let manual = asymmetric_wrap_pixel(&device, &queue, true);

    // v = 1.25 is past the bottom edge, so clamp-to-edge samples the blue row.
    assert_eq!(hardware, [0, 0, 255, 255], "hardware sampler");
    assert_eq!(
        manual, hardware,
        "manual filtering must wrap each axis like the sampler"
    );
}
