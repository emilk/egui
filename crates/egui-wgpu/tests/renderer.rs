//! Tests for [`egui_wgpu::Renderer`] that run on wgpu's `noop` backend.
//!
//! The noop backend needs no GPU, but wgpu still validates everything the
//! renderer encodes, so these tests catch real API misuse anywhere.

// The noop backend is native only.
#![cfg(not(target_arch = "wasm32"))]

use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use epaint::{
    ClippedPrimitive, Color32, ImageDelta, Mesh, Primitive, Rect, TextureId, Vertex, pos2,
    textures::TextureOptions, vec2,
};

const SCREEN: ScreenDescriptor = ScreenDescriptor {
    size_in_pixels: [64, 64],
    pixels_per_point: 1.0,
};

fn noop_device() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default())
}

fn triangle(texture_id: TextureId) -> Mesh {
    Mesh {
        indices: vec![0, 1, 2],
        vertices: vec![
            Vertex {
                pos: pos2(0.0, 0.0),
                uv: pos2(0.0, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(32.0, 0.0),
                uv: pos2(1.0, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(0.0, 32.0),
                uv: pos2(0.0, 1.0),
                color: Color32::WHITE,
            },
        ],
        texture_id,
    }
}

fn clipped(primitive: Primitive) -> ClippedPrimitive {
    ClippedPrimitive {
        clip_rect: Rect::from_min_size(Default::default(), vec2(64.0, 64.0)),
        primitive,
    }
}

/// Paint `paint_jobs` once, the way an integration would.
fn paint(
    renderer: &mut Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    paint_jobs: &[ClippedPrimitive],
) {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());

    renderer.update_buffers(device, queue, &mut encoder, paint_jobs, &SCREEN);

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d {
            width: SCREEN.size_in_pixels[0],
            height: SCREEN.size_in_pixels[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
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

    queue.submit([encoder.finish()]);
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the noop device should not fail to poll");
}

fn renderer(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
    let mut renderer = Renderer::new(
        device,
        wgpu::TextureFormat::Rgba8Unorm,
        RendererOptions::default(),
    );
    // Meshes with a missing texture are skipped, and then their buffer slices are
    // never used. Register a texture so that the meshes are actually drawn.
    renderer.update_texture(
        device,
        queue,
        TextureId::Managed(0),
        &ImageDelta::full(
            epaint::ColorImage::filled([4, 4], Color32::WHITE),
            TextureOptions::LINEAR,
        ),
    );
    renderer
}

/// A mesh with vertices but no triangles is accepted by `update_buffers`,
/// so `render` must not panic on it.
#[test]
fn mesh_without_indices() {
    let (device, queue) = noop_device();
    let mut renderer = renderer(&device, &queue);

    let mut mesh = triangle(TextureId::Managed(0));
    mesh.indices.clear();

    paint(
        &mut renderer,
        &device,
        &queue,
        &[clipped(Primitive::Mesh(mesh))],
    );
}

/// Same for a completely empty mesh.
#[test]
fn empty_mesh() {
    let (device, queue) = noop_device();
    let mut renderer = renderer(&device, &queue);

    paint(
        &mut renderer,
        &device,
        &queue,
        &[clipped(Primitive::Mesh(Mesh::default()))],
    );
}

/// The meshes that draw nothing must not desync the buffer slices of the
/// meshes that do.
#[test]
fn empty_and_non_empty_meshes() {
    let (device, queue) = noop_device();
    let mut renderer = renderer(&device, &queue);

    let mut no_indices = triangle(TextureId::Managed(0));
    no_indices.indices.clear();

    paint(
        &mut renderer,
        &device,
        &queue,
        &[
            clipped(Primitive::Mesh(Mesh::default())),
            clipped(Primitive::Mesh(no_indices)),
            clipped(Primitive::Mesh(triangle(TextureId::Managed(0)))),
        ],
    );
}
