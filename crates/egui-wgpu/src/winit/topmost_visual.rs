//! See [`TopmostVisual`].

use core::ffi::c_void;

use epaint::mutex::Mutex;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectComposition::{IDCompositionDevice, IDCompositionTarget};
use windows::core::Interface as _;
use winit::raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle};

/// Why egui can't present above the child windows of a window.
#[derive(Debug, thiserror::Error)]
pub enum TopmostVisualError {
    /// The window has no handle.
    #[error(transparent)]
    Handle(#[from] HandleError),

    /// The window isn't a Win32 window.
    #[error("The window has no Win32 handle")]
    NotWin32,

    /// `DirectComposition` is missing, or one of its calls failed.
    #[error("DirectComposition failed: {0}")]
    DirectComposition(#[from] windows::core::Error),

    /// wgpu can't create the surface, e.g. because the instance lacks the DX12 backend.
    #[error(transparent)]
    CreateSurface(#[from] wgpu::CreateSurfaceError),

    /// The adapter that egui renders with can't present to the visual.
    #[error("The wgpu adapter can't present to a DirectComposition visual. That needs DX12")]
    UnsupportedAdapter,
}

/// A `DirectComposition` visual that covers a window, above the child windows of the window.
///
/// egui presents into it, so it paints over the child windows, such as a web view. They show
/// through where egui clears its surface.
///
/// wgpu's own `Dx12SwapchainKind::DxgiFromVisual` puts its visual below the child windows.
pub struct TopmostVisual(Mutex<Inner>);

struct Inner {
    device: IDCompositionDevice,

    /// Holds the visual in the window, as its root.
    _target: IDCompositionTarget,
}

// SAFETY: windows-rs doesn't mark these interfaces as `Send`, because they aren't agile.
// But they aren't tied to a COM apartment, since we don't create them through COM.
// wgpu-hal moves its own DirectComposition objects between threads the same way.
// The mutex makes sure only one thread uses them at a time.
unsafe impl Send for Inner {}

impl TopmostVisual {
    /// Creates a surface for `window` that presents into a new [`TopmostVisual`].
    ///
    /// `adapter` is the adapter that will render to the surface, if it is known.
    pub fn create_surface(
        instance: &wgpu::Instance,
        adapter: Option<&wgpu::Adapter>,
        window: &impl HasWindowHandle,
    ) -> Result<(wgpu::Surface<'static>, Self), TopmostVisualError> {
        profiling::function_scope!();

        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            return Err(TopmostVisualError::NotWin32);
        };
        let hwnd = HWND(handle.hwnd.get() as *mut c_void);

        // SAFETY: COM calls on the objects created here, and on a live window.
        let (device, target, visual) = unsafe {
            let device = create_device()?;
            let topmost = true;
            let target = device.CreateTargetForHwnd(hwnd, topmost)?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&visual)?;
            (device, target, visual)
        };

        // SAFETY: `visual` is a live `IDCompositionVisual`. The surface keeps its own reference.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                visual.as_raw(),
            ))
        }?;
        if adapter.is_some_and(|adapter| !adapter.is_surface_supported(&surface)) {
            return Err(TopmostVisualError::UnsupportedAdapter);
        }

        let topmost_visual = Self(Mutex::new(Inner {
            device,
            _target: target,
        }));
        Ok((surface, topmost_visual))
    }

    /// Shows the swap chain that wgpu sets as the content of the visual when it configures the
    /// surface.
    pub fn commit(&self) -> windows::core::Result<()> {
        // SAFETY: A COM call without arguments on a live device.
        unsafe { self.0.lock().device.Commit() }
    }
}

/// Creates a `DirectComposition` device.
///
/// Like wgpu, this loads `dcomp.dll` at run time, so that apps that never present above child
/// windows don't depend on it.
fn create_device() -> windows::core::Result<IDCompositionDevice> {
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{GUID, HRESULT, s, w};

    /// The signature of `DCompositionCreateDevice2`.
    type CreateDevice2 = unsafe extern "system" fn(
        rendering_device: *mut c_void,
        iid: *const GUID,
        device: *mut *mut c_void,
    ) -> HRESULT;

    // SAFETY: `dcomp.dll` exports `DCompositionCreateDevice2` with the signature above. The
    // library is never freed, so the function stays valid. With a null rendering device, the
    // function creates a device that hosts swap chains, and returns it as the given interface.
    unsafe {
        let dcomp = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let create_device = GetProcAddress(dcomp, s!("DCompositionCreateDevice2"))
            .ok_or_else(windows::core::Error::from_thread)?;
        let create_device = core::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            CreateDevice2,
        >(create_device);

        let mut device = core::ptr::null_mut();
        create_device(core::ptr::null_mut(), &IDCompositionDevice::IID, &raw mut device).ok()?;
        Ok(IDCompositionDevice::from_raw(device))
    }
}
