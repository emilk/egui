//! Every depth/stencil format that [`egui_wgpu::depth_format_from_bits`] can return must be
//! usable on the device that egui-wgpu's default setup requests.

/// An adapter from wgpu's noop backend, which is deterministic and available everywhere.
fn noop_adapter() -> (wgpu::Instance, wgpu::Adapter) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions::enabled(),
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: None,
        ..Default::default()
    }))
    .expect("the noop backend always has an adapter");
    (instance, adapter)
}

#[test]
fn every_depth_stencil_format_works_on_the_default_device() {
    let (_instance, adapter) = noop_adapter();
    let device_descriptor =
        egui_wgpu::WgpuSetupCreateNew::without_display_handle().device_descriptor;
    let (device, _queue) = pollster::block_on(adapter.request_device(&device_descriptor(&adapter)))
        .expect("egui-wgpu's default device descriptor must work on this adapter");

    for (depth_buffer, stencil_buffer) in [(0, 8), (16, 0), (24, 0), (24, 8), (32, 0), (32, 8)] {
        let format = egui_wgpu::depth_format_from_bits(depth_buffer, stencil_buffer)
            .expect("this depth/stencil bit combination maps to a format");

        // Pipeline creation validates the format against the features the device has.
        let _renderer = egui_wgpu::Renderer::new(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            egui_wgpu::RendererOptions {
                depth_stencil_format: Some(format),
                ..Default::default()
            },
        );
    }
}
