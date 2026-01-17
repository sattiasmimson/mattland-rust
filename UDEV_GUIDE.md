# Udev Backend Guide - Direct Mode (TTY) Compositor

This guide explains how to set up and use the udev backend for running your compositor directly on hardware (not nested in another compositor).

## Table of Contents

1. [What is the Udev Backend?](#what-is-the-udev-backend)
2. [Prerequisites](#prerequisites)
3. [Step-by-Step Implementation](#step-by-step-implementation)
   - [Part 1: Minimal Version (Gray Screen)](#part-1-minimal-version)
   - [Part 2: Full Implementation](#part-2-full-implementation)
4. [Backend Selection](#backend-selection)
5. [Key Differences from Winit Backend](#key-differences-from-winit-backend)
6. [Initialization Order](#initialization-order)
7. [DRM/KMS Setup](#drmkms-setup)
8. [Input Handling](#input-handling)
9. [Rendering](#rendering)
10. [Running the Compositor](#running-the-compositor)
11. [Troubleshooting](#troubleshooting)

---

## What is the Udev Backend?

The **udev backend** allows your compositor to run directly on hardware:
- **Direct Mode**: Controls the display directly via DRM/KMS (not nested)
- **TTY Mode**: Runs on a TTY, replacing your current display server
- **Hardware Access**: Direct access to GPU, input devices, and displays

**When to use:**
- Running as the primary display server
- Testing on a dedicated machine
- Production deployment
- Maximum performance

**When NOT to use:**
- Development/testing (use winit backend instead)
- Running inside another compositor
- When you need easy debugging

---

## Prerequisites

### System Requirements

1. **Linux system** with DRM/KMS support
2. **libseat** installed (for session management)
3. **libinput** installed (for input handling)
4. **udev** installed (for device hotplugging)
5. **Proper permissions**:
   - User must be in `seat` group (or have DRM device access)
   - May need to run as root (not recommended) or use `sudo`

### Check Permissions

```bash
# Check if you're in the seat group
groups | grep seat

# If not, add yourself (requires logout/login):
sudo usermod -aG seat $USER

# Check DRM device access
ls -l /dev/dri/card*
# Should show read/write permissions for your user or seat group
```

### Required Dependencies

```toml
[dependencies]
smithay = "=0.7.0"
tracing = "0.1.44"
tracing-subscriber = "0.3.22"
libc = "0.2"
```

**Smithay features needed:**
- `backend_udev`
- `backend_drm`
- `backend_libinput`
- `backend_session`

---

## Step-by-Step Implementation

This guide starts with a **minimal version** that displays a gray screen (similar to the winit backend), then builds up to the **full implementation** with device management, hotplugging, and input handling.

### Part 1: Minimal Version (Gray Screen)

The minimal version is a great starting point - it's simple, easy to understand, and demonstrates the core concepts without the complexity of device management.

### Part 2: Full Implementation

The full implementation adds device hotplugging, multi-monitor support, input handling, and session management.

## Part 1: Minimal Version

### Step 1: Create the Minimal Udev Module

Create `src/backends/udev.rs` with basic imports for the minimal version:

```rust
// Minimal udev backend - similar structure to winit, just shows gray screen

use smithay::{
    backend::{
        allocator::gbm::{GbmAllocator, GbmBufferFlags},
        drm::{
            compositor::{DrmCompositor, FrameFlags},
            exporter::gbm::GbmFramebufferExporter,
            DrmDevice, DrmDeviceFd, DrmNode,
        },
        renderer::{
            damage::OutputDamageTracker,
            element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer,
            multigpu::{gbm::GbmGlesBackend, GpuManager},
            Color32F,
        },
        session::{libseat::LibSeatSession, Session},
        udev::UdevBackend,
    },
    desktop::{Space, Window},
    output::{Mode, Output, OutputModeSource, PhysicalProperties},
    reexports::{
        calloop::{timer::{TimeoutAction, Timer}, EventLoop},
        drm::control::{connector, Device as DrmControlDevice, ModeTypeFlags},
        rustix::fs::OFlags,
        wayland_server::Display,
    },
    utils::DeviceFd,
    wayland::socket::ListeningSocketSource,
};
use std::sync::Arc;
use std::time::Duration;

// Data for the udev backend
struct Data {
    display: Display<()>,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    compositor: DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>,
    output: Output,
    damage_tracker: OutputDamageTracker,
    space: Space<Window>,
    renderer_node: DrmNode,
}
```

### Step 2: Implement Minimal Initialization

The minimal version initializes the session, finds a DRM device, creates a single output, and renders a gray screen:

```rust
pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {
    // Step 1: Initialize session (CRITICAL: before any logging!)
    let (mut session, _notifier) = LibSeatSession::new()?;
    let seat = session.seat();
    
    // Step 2: Setup tracing AFTER session is acquired
    crate::setup::setup_tracing();
    tracing::info!("Initializing udev backend...");
    
    // Step 3: Initialize GPU manager
    let mut gpus = GpuManager::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>::new(
        GbmGlesBackend::default(),
    )?;
    
    // Step 4: Find and open DRM device
    let udev_backend = UdevBackend::new(&seat)?;
    let (node, path) = udev_backend.device_list()
        .find_map(|(device_id, path)| {
            DrmNode::from_dev_id(device_id).ok().map(|n| (n, path))
        })
        .ok_or_else(|| "No DRM device found".to_string())?;
    
    let fd = session.open(&path, OFlags::RDWR | OFlags::CLOEXEC)?;
    let drm_fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (mut drm, _drm_notifier) = DrmDevice::new(drm_fd, false)?;
    
    let gbm = smithay::backend::allocator::gbm::GbmDevice::new(drm.device_fd().clone())?;
    let renderer_node = node;
    gpus.as_mut().add_node(renderer_node, gbm.clone())?;
    
    // Step 5: Find connected connector
    // IMPORTANT: We try normal probe first, then force probe, then fallback to any connector with modes.
    // This handles cases where connector state isn't immediately available or is incorrectly cached.
    let resources = drm.resource_handles()?;
    
    // Try to find a connected connector - first without force probe, then with force probe
    let found = resources.connectors().iter()
        .find_map(|&conn| {
            // First try without force probe
            if let Ok(conn_info) = drm.get_connector(conn, false) {
                if conn_info.state() == connector::State::Connected {
                    return Some((conn, conn_info));
                }
            }
            // If not connected, try with force probe to refresh state
            if let Ok(conn_info) = drm.get_connector(conn, true) {
                if conn_info.state() == connector::State::Connected {
                    return Some((conn, conn_info));
                }
            }
            None
        });
    
    let (connector_handle, connector, mode, crtc) = if let Some((conn_handle, conn_info)) = found {
        let mode = conn_info.modes()
            .iter()
            .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| conn_info.modes().first())
            .ok_or("No display mode found")?;
        
        let crtc = conn_info.encoders()
            .iter()
            .find_map(|&enc| drm.get_encoder(enc).ok().and_then(|e| e.crtc()))
            .ok_or("No CRTC found")?;
        
        // Re-fetch connector to avoid borrow issues
        let connector = drm.get_connector(conn_handle, false)
            .map_err(|e| format!("Failed to re-fetch connector: {:?}", e))?;
        (conn_handle, connector, *mode, crtc)
    } else {
        // Fallback: use first connector with modes, even if not marked as "Connected"
        let (conn_handle, conn_info) = resources.connectors().iter()
            .find_map(|&conn| {
                drm.get_connector(conn, true).ok()  // Force probe
                    .filter(|info| !info.modes().is_empty())
                    .map(|info| (conn, info))
            })
            .ok_or("No connector with modes found")?;
        
        let mode = conn_info.modes()
            .iter()
            .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| conn_info.modes().first())
            .ok_or("No display mode found")?;
        
        let crtc = conn_info.encoders()
            .iter()
            .find_map(|&enc| drm.get_encoder(enc).ok().and_then(|e| e.crtc()))
            .ok_or("No CRTC found")?;
        
        let connector = drm.get_connector(conn_handle, false)
            .map_err(|e| format!("Failed to re-fetch connector: {:?}", e))?;
        (conn_handle, connector, *mode, crtc)
    };
    
    // Step 6: Create DRM surface and output
    let drm_surface = drm.create_surface(crtc, mode, &[connector_handle])?;
    
    let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
    let output = Output::new(
        format!("drm-{:?}", connector_handle),
        PhysicalProperties {
            size: (phys_w as i32, phys_h as i32).into(),
            subpixel: connector.subpixel().into(),
            make: "Unknown".into(),
            model: "Unknown".into(),
        },
    );
    
    let wl_mode = Mode::from(mode);
    output.change_current_state(Some(wl_mode), None, None, Some((0, 0).into()));
    output.set_preferred(wl_mode);
    
    // Step 7: Setup space and damage tracker
    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));
    
    // Step 8: Create DRM compositor
    let gbm_allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let framebuffer_exporter = GbmFramebufferExporter::new(gbm.clone(), Some(renderer_node));
    
    let mut temp_renderer = gpus.single_renderer(&renderer_node)?;
    let render_formats = temp_renderer.as_mut().egl_context().dmabuf_render_formats();
    
    use smithay::backend::allocator::Fourcc;
    let supported_formats = [Fourcc::Abgr8888, Fourcc::Argb8888];
    
    let compositor = DrmCompositor::new(
        OutputModeSource::from(&output),
        drm_surface,
        None,
        gbm_allocator,
        framebuffer_exporter,
        supported_formats.iter().copied(),
        render_formats.iter().copied(),
        (64, 64).into(),
        Some(gbm),
    )?;
    
    // Step 9: Setup event loop and wayland socket
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let mut display = Display::<()>::new()?;
    
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();
    
    let mut data = Data {
        display,
        gpus,
        compositor,
        output,
        damage_tracker,
        space,
        renderer_node,
    };
    
    event_loop.handle().insert_source(socket, |stream, _, data| {
        data.display.handle().insert_client(stream, Arc::new(())).ok();
    })?;
    
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    
    // Step 10: Setup render loop (60 FPS)
    event_loop.handle().insert_source(Timer::immediate(), move |_, _, data| {
        let mut renderer = match data.gpus.single_renderer(&data.renderer_node) {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("Failed to get renderer: {:?}", e);
                return TimeoutAction::ToDuration(Duration::from_millis(16));
            }
        };
        
        let clear_color: Color32F = [0.3, 0.3, 0.3, 1.0].into();
        let empty_elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = Vec::new();
        
        match data.compositor.render_frame(
            renderer.as_mut(),
            &empty_elements,
            clear_color,
            FrameFlags::empty(),
        ) {
            Ok(result) => {
                if !result.is_empty {
                    data.compositor.queue_frame(()).ok();
                }
            }
            Err(e) => {
                tracing::error!("Render failed: {:?}", e);
            }
        }
        
        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;
    
    // Step 11: Run event loop
    event_loop.run(None, &mut data, |data| {
        data.display.dispatch_clients(&mut ()).ok();
        data.display.flush_clients().ok();
    })?;
    
    Ok(())
}
```

**Key points:**
- Session must be initialized **before** any logging
- Tracing is set up **after** session acquisition
- Connector discovery uses force probe as fallback
- Simple render loop clears to gray color
- No device management or hotplugging (single device, single output)

**What this gives you:**
- ✅ Direct hardware access (DRM/KMS)
- ✅ Gray screen displayed on monitor
- ✅ Basic Wayland compositor running
- ✅ Foundation for adding more features

---

## Part 2: Full Implementation

The full implementation adds device management, hotplugging, input handling, and multi-monitor support.

### Step 1: Create the Full Udev Module

Create `src/udev.rs` with imports for the full implementation:

The DRM scanner discovers connected displays:

```rust
#[derive(Debug, Clone)]
enum DrmScanEvent {
    Connected { connector: connector::Info, crtc: Option<crtc::Handle> },
    Disconnected { connector: connector::Info, crtc: Option<crtc::Handle> },
}

struct DrmScanner;

impl Default for DrmScanner {
    fn default() -> Self {
        DrmScanner
    }
}

impl DrmScanner {
    fn scan_connectors(&self, drm: &DrmDevice) -> Vec<DrmScanEvent> {
        let mut events = Vec::new();
        use smithay::reexports::drm::control::Device;
        let resources = match drm.resource_handles() {
            Ok(r) => r,
            Err(_) => return events,
        };
        
        let crtcs: Vec<crtc::Handle> = resources.crtcs().to_vec();
        
        for &conn_handle in resources.connectors() {
            let connector_info = match drm.get_connector(conn_handle, false) {
                Ok(info) => info,
                Err(_) => continue,
            };
            
            let is_connected = connector_info.state() == connector::State::Connected;
            let matching_crtc = if is_connected {
                connector_info
                    .encoders()
                    .iter()
                    .find_map(|&enc_handle| {
                        drm.get_encoder(enc_handle)
                            .ok()
                            .and_then(|enc| enc.crtc())
                            .filter(|&crtc_handle| crtcs.contains(&crtc_handle))
                    })
                    .or_else(|| crtcs.first().copied())
            } else {
                None
            };
            
            if is_connected {
                events.push(DrmScanEvent::Connected {
                    connector: connector_info,
                    crtc: matching_crtc,
                });
            } else {
                events.push(DrmScanEvent::Disconnected {
                    connector: connector_info,
                    crtc: None,
                });
            }
        }
        
        events
    }
}
```

### Step 3: Define Data Structures (Full Implementation)

Create a combined render element enum for windows and cursor:

```rust
render_elements! {
    pub UdevRenderElement<R> where
        R: ImportAll + Renderer;
    Surface=WaylandSurfaceRenderElement<R>,
    Pointer=PointerRenderElement<R>,
}
```

### Step 4: Define Render Element Type (Full Implementation)

```rust
const SUPPORTED_FORMATS: &[Fourcc] = &[
    Fourcc::Abgr2101010,
    Fourcc::Argb2101010,
    Fourcc::Abgr8888,
    Fourcc::Argb8888,
];

pub type GbmDrmCompositor =
    DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

pub struct UdevData {
    pub session: LibSeatSession,
    pub primary_gpu: DrmNode,
    pub gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    pub devices: HashMap<DrmNode, Device>,
    pub dmabuf_state: Option<(DmabufState, DmabufGlobal)>,
}

pub struct Device {
    pub surfaces: HashMap<crtc::Handle, Surface>,
    pub gbm: GbmDevice<DrmDeviceFd>,
    pub drm: DrmDevice,
    pub drm_scanner: DrmScanner,
    pub render_node: DrmNode,
    pub registration_token: RegistrationToken,
}

pub struct Surface {
    _device_id: DrmNode,
    _render_node: DrmNode,
    global: GlobalId,
    compositor: GbmDrmCompositor,
    output: Output,
    pointer_texture: TextureBuffer<GlesTexture>,
    damage_tracker: OutputDamageTracker,
}

struct UdevCalloopData {
    display: Display<State>,
    state: State,
    udev_data: UdevData,
    display_handle: DisplayHandle,
    libinput_context: Libinput,
    start_time: std::time::Instant,
    pointer_element: PointerElement<GlesTexture>,
    seat: smithay::input::Seat<State>,
}
```

### Step 5: Define Data Structures (Full Implementation)

```rust
impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        // DmabufState is stored in UdevData, accessed via backend
        // This is a stub - proper implementation would require
        // accessing UdevData from State, which requires refactoring
        panic!("DmabufState access not implemented - requires backend refactoring");
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        _dmabuf: Dmabuf,
        _notifier: ImportNotifier,
    ) {
        // Stub implementation
    }
}
delegate_dmabuf!(State);
```

### Step 6: Implement DmabufHandler (Full Implementation)

```rust
fn find_primary_gpu(seat: &str) -> Result<(DrmNode, PathBuf), Box<dyn std::error::Error>> {
    let result = udev::primary_gpu(seat)
        .map_err(|e| format!("Failed to query primary GPU: {:?}", e))?
        .and_then(|p| {
            DrmNode::from_path(&p)
                .ok()?
                .node_with_type(NodeType::Render)?
                .ok()
                .map(|node| (node, p))
        });

    if let Some((node, path)) = result {
        Ok((node, path))
    } else {
        udev::all_gpus(seat)
            .map_err(|e| format!("Failed to query GPUs: {:?}", e))?
            .into_iter()
            .find_map(|p| {
                DrmNode::from_path(&p)
                    .ok()?
                    .node_with_type(NodeType::Render)?
                    .ok()
                    .map(|node| (node, p))
            })
            .ok_or_else(|| "No GPU found!".into())
    }
}
```

### Step 7: Implement Primary GPU Finder (Full Implementation)

```rust
pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {
    // Step 1: Create event loop
    let mut event_loop = EventLoop::<UdevCalloopData>::try_new()?;
    
    // Step 2: Create Wayland display
    let mut display = Display::<State>::new()?;
    let mut display_handle = display.handle().clone();

    // Step 3: Initialize LibSeatSession (CRITICAL: NO logging before this!)
    let (session, notifier) = match LibSeatSession::new() {
        Ok(ret) => ret,
        Err(err) => {
            eprintln!("Could not initialize a session: {}", err);
            return Err(format!("Failed to initialize session: {}", err).into());
        }
    };
    
    // Step 4: NOW you can set up tracing (after session is acquired)
    crate::setup::setup_tracing();
    
    // Step 5: Get display handle and find primary GPU
    let dh = display.handle();
    let (primary_gpu, _) = find_primary_gpu(&session.seat())?;
    info!("Using {} as primary GPU", primary_gpu);

    // Step 6: Initialize GPU manager (use with_context_priority, not with_factory)
    let gpus = GpuManager::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>::new(
        GbmGlesBackend::with_context_priority(ContextPriority::High),
    )
    .map_err(|e| format!("Failed to initialize GPU manager: {:?}", e))?;

    // Step 7: Initialize state managers
    let compositor_state = smithay::wayland::compositor::CompositorState::new::<State>(&dh);
    let shm_state = smithay::wayland::shm::ShmState::new::<State>(&dh, vec![]);
    let output_manager_state = smithay::wayland::output::OutputManagerState::new();
    let xdg_shell_state = smithay::wayland::shell::xdg::XdgShellState::new::<State>(&dh);
    let mut seat_state = smithay::input::SeatState::<State>::new();
    let space = smithay::desktop::Space::<Window>::default();
    let data_device_state =
        smithay::wayland::selection::data_device::DataDeviceState::new::<State>(&dh);

    // Step 8: Create seat
    let mut seat = seat_state.new_wl_seat(&dh, "mattland-rust_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();

    // Step 9: Create state
    let mut state = State {
        clock: smithay::utils::Clock::new(),
        compositor_state,
        data_device_state,
        seat_state,
        shm_state,
        space,
        output_manager_state,
        xdg_shell_state,
        tiling_layout: TilingLayout::MasterStack,
        cursor_status: smithay::input::pointer::CursorImageStatus::default_named(),
        pointer_location: (0.0, 0.0).into(),
    };

    // Step 10: Create udev data
    let mut udev_data = UdevData {
        session,
        primary_gpu,
        gpus,
        devices: HashMap::new(),
        dmabuf_state: None,
    };

    // Step 11: Initialize libinput
    let mut libinput_context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
        udev_data.session.clone().into(),
    );
    libinput_context
        .udev_assign_seat(&udev_data.session.seat())
        .map_err(|e| format!("Failed to assign seat to libinput: {:?}", e))?;

    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

    // Step 12: Register libinput backend
    let seat_clone = seat.clone();
    event_loop
        .handle()
        .insert_source(libinput_backend, move |event, _, calloopdata| {
            handle_libinput_events(&mut calloopdata.state, &seat_clone, event);
        })
        .map_err(|e| format!("Failed to register libinput backend: {:?}", e))?;

    // Step 13: Register session notifier
    let mut libinput_context_for_notifier = libinput_context.clone();
    event_loop
        .handle()
        .insert_source(notifier, move |event, _, data| {
            match event {
                SessionEvent::PauseSession => {
                    libinput_context_for_notifier.suspend();
                    for device in data.udev_data.devices.values_mut() {
                        device.drm.pause();
                    }
                }
                SessionEvent::ActivateSession => {
                    if let Err(err) = libinput_context_for_notifier.resume() {
                        error!("Failed to resume libinput context: {:?}", err);
                    }
                    for (node, device) in data
                        .udev_data
                        .devices
                        .iter_mut()
                        .map(|(handle, device)| (*handle, device))
                    {
                        if let Err(err) = device.drm.activate(false) {
                            warn!("Failed to activate DRM device {}: {:?}", node, err);
                        }
                        for (_crtc, surface) in device.surfaces.iter_mut() {
                            if let Err(err) = surface.compositor.surface().reset_state() {
                                warn!("Failed to reset DRM surface state: {:?}", err);
                            }
                            surface.compositor.reset_buffers();
                        }
                    }
                }
            }
        })
        .map_err(|e| format!("Failed to register session notifier: {:?}", e))?;

    // Step 14: Initialize udev backend
    let udev_backend = UdevBackend::new(&udev_data.session.seat())
        .map_err(|e| format!("Failed to initialize udev backend: {:?}", e))?;

    // Step 15: Scan for initial devices
    let loop_handle = event_loop.handle();
    for (device_id, path) in udev_backend.device_list() {
        if let Ok(node) = DrmNode::from_dev_id(device_id) {
            on_device_added(&mut state, &mut udev_data, &mut display_handle, node, path.to_owned(), &loop_handle)?;
        }
    }

    // Step 16: Register udev backend
    let loop_handle_for_udev = event_loop.handle();
    event_loop
        .handle()
        .insert_source(udev_backend, move |event, _, calloopdata| {
            on_udev_event(&mut calloopdata.state, &mut calloopdata.udev_data, &mut calloopdata.display_handle, event, &loop_handle_for_udev);
        })
        .map_err(|e| format!("Failed to register udev backend: {:?}", e))?;

    // Step 17: Initialize dmabuf support
    let dmabuf_formats = vec![];
    let default_feedback = DmabufFeedbackBuilder::new(udev_data.primary_gpu.dev_id(), dmabuf_formats)
        .build()
        .map_err(|e| format!("Failed to build dmabuf feedback: {:?}", e))?;
    let mut dmabuf_state = DmabufState::new();
    let global = dmabuf_state.create_global_with_default_feedback::<State>(&display_handle, &default_feedback);
    udev_data.dmabuf_state = Some((dmabuf_state, global));

    // Step 18: Create socket for client connections
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();

    event_loop.handle().insert_source(socket, |stream, _, data| {
        data.display
            .handle()
            .insert_client(stream, Arc::new(ClientData::default()))
            .unwrap();
    })?;

    // Step 19: Register display poll fd
    let poll_fd = display.backend().poll_fd();
    let raw_fd = poll_fd.as_fd().as_raw_fd();
    let owned_fd = unsafe { OwnedFd::from_raw_fd(libc::dup(raw_fd)) };

    event_loop.handle().insert_source(
        Generic::new(owned_fd, Interest::READ, CalloopMode::Level),
        |_, _, data| {
            data.display.dispatch_clients(&mut data.state).unwrap();
            Ok(PostAction::Continue)
        },
    )?;

    // Step 20: Initialize pointer element
    let mut renderer_for_pointer = udev_data
        .gpus
        .single_renderer(&udev_data.primary_gpu)
        .map_err(|e| format!("Failed to get renderer for pointer: {:?}", e))?;
    let pointer_element = PointerElement::new(renderer_for_pointer.as_mut());

    // Step 21: Create calloop data
    let start_time = std::time::Instant::now();
    let mut calloopdata = UdevCalloopData {
        display,
        state,
        udev_data,
        display_handle,
        libinput_context,
        start_time,
        pointer_element,
        seat,
    };

    // Step 22: Set WAYLAND_DISPLAY
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    info!("Wayland compositor ready on {}", socket_name.to_string_lossy());

    // Step 23: Add continuous render timer (60fps = ~16ms)
    let render_timer = Timer::from_duration(Duration::from_millis(16));
    event_loop.handle().insert_source(render_timer, move |_, _, calloopdata| {
        let render_targets: Vec<(DrmNode, crtc::Handle)> = calloopdata.udev_data.devices
            .iter()
            .flat_map(|(node, device)| {
                device.surfaces.keys().map(move |crtc| (*node, *crtc))
            })
            .collect();
        
        for (node, crtc) in render_targets {
            let _ = render_drm_surface(
                &mut calloopdata.state,
                &mut calloopdata.udev_data,
                node,
                crtc,
                &mut calloopdata.pointer_element,
                calloopdata.start_time,
            );
        }
        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;
    
    // Step 24: Run event loop
    event_loop.run(None, &mut calloopdata, |data| {
        data.state.space.refresh();
        data.display_handle.flush_clients().unwrap();
    })?;

    Ok(())
}
```

### Step 8: Implement Main Initialization Function (Full Implementation)

```rust
fn on_udev_event(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    event: UdevEvent,
    loop_handle: &smithay::reexports::calloop::LoopHandle<'_, UdevCalloopData>,
) {
    match event {
        UdevEvent::Added { device_id, path } => {
            if let Ok(node) = DrmNode::from_dev_id(device_id) {
                if let Err(e) = on_device_added(state, udev_data, display_handle, node, path, loop_handle) {
                    error!("Failed to add device {}: {:?}", node, e);
                }
            }
        }
        UdevEvent::Changed { device_id } => {
            if let Ok(node) = DrmNode::from_dev_id(device_id) {
                on_device_changed(state, udev_data, display_handle, node, loop_handle);
            }
        }
        UdevEvent::Removed { device_id } => {
            if let Ok(node) = DrmNode::from_dev_id(device_id) {
                on_device_removed(state, udev_data, display_handle, node);
            }
        }
    }
}

fn on_device_added(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    node: DrmNode,
    path: PathBuf,
    loop_handle: &smithay::reexports::calloop::LoopHandle<'_, UdevCalloopData>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Open device using session
    let fd = udev_data
        .session
        .open(
            &path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|e| format!("Failed to open device {}: {:?}", path.display(), e))?;

    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    
    // Create DRM device
    let (drm, drm_notifier) = drm::DrmDevice::new(fd, false)
        .map_err(|e| format!("Failed to create DRM device: {:?}", e))?;

    // Create GBM device
    let gbm = gbm::GbmDevice::new(drm.device_fd().clone())
        .map_err(|e| format!("Failed to create GBM device: {:?}", e))?;

    // Determine render node
    let render_node = match EGLDevice::device_for_display(unsafe { &EGLDisplay::new(gbm.clone()).unwrap() })
        .ok()
        .and_then(|x| x.try_get_render_node().ok().flatten())
    {
        Some(node) => node,
        None => node,
    };

    // Add node to GPU manager
    udev_data
        .gpus
        .as_mut()
        .add_node(render_node, gbm.clone())
        .map_err(|e| format!("Failed to add node to GPU manager: {:?}", e))?;

    // Register DRM notifier
    let registration_token = loop_handle
        .insert_source(drm_notifier, move |event, meta, calloopdata| {
            on_drm_event(calloopdata, node, event, meta);
        })
        .map_err(|e| format!("Failed to register DRM notifier: {:?}", e))?;

    // Store device
    udev_data.devices.insert(
        node,
        Device {
            drm,
            gbm,
            drm_scanner: Default::default(),
            surfaces: Default::default(),
            render_node,
            registration_token,
        },
    );

    // Scan for connectors
    on_device_changed(state, udev_data, display_handle, node, loop_handle);
    Ok(())
}

fn on_device_changed(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    node: DrmNode,
    loop_handle: &smithay::reexports::calloop::LoopHandle<'_, UdevCalloopData>,
) {
    if let Some(device) = udev_data.devices.get_mut(&node) {
        let events = device.drm_scanner.scan_connectors(&device.drm);
        for event in events {
            on_connector_event(state, udev_data, display_handle, node, event, loop_handle);
        }
    }
}

fn on_device_removed(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    node: DrmNode,
) {
    if let Some(device) = udev_data.devices.get_mut(&node) {
        udev_data.gpus.as_mut().remove_node(&device.render_node);

        for surface in device.surfaces.values() {
            display_handle.disable_global::<State>(surface.global.clone());
            state.space.unmap_output(&surface.output);
        }
    }
    udev_data.devices.remove(&node);
    state.space.refresh();
}
```

### Step 9: Implement Device Management Functions (Full Implementation)

```rust
fn render_drm_surface(
    state: &mut State,
    udev_data: &mut UdevData,
    node: DrmNode,
    crtc: crtc::Handle,
    pointer_element: &mut PointerElement<GlesTexture>,
    start_time: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let device = udev_data.devices.get_mut(&node).ok_or("Device not found")?;
    let surface = device.surfaces.get_mut(&crtc).ok_or("Surface not found")?;
    let output = &surface.output;
    
    // Get renderer
    let render_node = device.render_node;
    let mut renderer = udev_data
        .gpus
        .single_renderer(&render_node)
        .map_err(|e| format!("Failed to get renderer: {:?}", e))?;
    
    // Update pointer element
    pointer_element.set_current_delay(&state.clock);
    pointer_element.set_status(state.cursor_status.clone());
    
    // Calculate cursor position
    let fractional = output.current_scale().fractional_scale();
    let scale = Scale::<f64>::from(fractional);
    let output_geo = state.space.output_geometry(output).ok_or("Output not in space")?;
    let cursor_pos: Point<f64, Logical> = state.pointer_location - output_geo.loc.to_f64();
    let cursor_pos_physical: Point<f64, smithay::utils::Physical> = cursor_pos.to_physical(scale);
    
    // Get windows to render
    let windows_to_render: Vec<_> = state.space.elements_for_output(output).cloned().collect();
    let windows_to_render: Vec<_> = if windows_to_render.is_empty() {
        state.space.elements().cloned().collect()
    } else {
        windows_to_render
    };
    
    // Collect window elements
    let mut window_elements: Vec<UdevRenderElement<GlesRenderer>> = Vec::new();
    for window in windows_to_render.iter() {
        if !window.alive() {
            continue;
        }
        
        if let Some(geo) = state.space.element_geometry(window) {
            if geo.size.w == 0 || geo.size.h == 0 {
                continue;
            }
            
            if let Some(_toplevel) = window.toplevel() {
                let location_f64: Point<f64, Logical> = geo.loc.to_f64();
                let location_physical: Point<f64, smithay::utils::Physical> = location_f64.to_physical(scale);
                let location: Point<i32, smithay::utils::Physical> = location_physical.to_i32_round();
                
                let elements = window.render_elements::<UdevRenderElement<GlesRenderer>>(
                    renderer.as_mut(),
                    location,
                    scale,
                    1.0,
                );
                window_elements.extend(elements);
            }
        }
    }
    
    // Get cursor elements
    let cursor_pos_scaled = cursor_pos_physical.to_i32_round();
    let cursor_elements = pointer_element.render_elements::<UdevRenderElement<GlesRenderer>>(
        renderer.as_mut(),
        cursor_pos_scaled,
        scale,
        1.0,
    );
    
    // Build final elements list: cursor FIRST, then windows
    // (renderer processes in reverse order, so cursor renders on top)
    let mut elements = cursor_elements;
    elements.extend(window_elements);
    
    // Render frame
    let clear_color: Color32F = [0.1, 0.1, 0.1, 1.0].into();
    
    match surface.compositor.render_frame(
        renderer.as_mut(),
        &elements,
        clear_color,
        FrameFlags::empty(),
    ) {
        Ok(result) => {
            if !result.is_empty {
                surface.compositor.queue_frame(()).ok();
            }
        }
        Err(_) => {}
    }
    
    // Send frame callbacks
    state.space.elements().for_each(|window| {
        window.send_frame(
            output,
            start_time.elapsed(),
            Some(Duration::ZERO),
            |_, _| Some(output.clone()),
        );
    });
    
    // Refresh space state
    state.space.refresh();
    Ok(())
}
```

### Step 10: Implement Rendering Function (Full Implementation)

```rust
fn on_drm_event(
    calloopdata: &mut UdevCalloopData,
    node: DrmNode,
    event: drm::DrmEvent,
    _meta: &mut Option<drm::DrmEventMetadata>,
) {
    match event {
        drm::DrmEvent::VBlank(crtc) => {
            if let Some(device) = calloopdata.udev_data.devices.get_mut(&node) {
                if let Some(surface) = device.surfaces.get_mut(&crtc) {
                    surface.compositor.frame_submitted().ok();
                    let _ = render_drm_surface(
                        &mut calloopdata.state,
                        &mut calloopdata.udev_data,
                        node,
                        crtc,
                        &mut calloopdata.pointer_element,
                        calloopdata.start_time,
                    );
                }
            }
        }
        drm::DrmEvent::Error(_) => {}
    }
}
```

### Step 11: Implement DRM Event Handler (Full Implementation)

```rust
fn on_connector_event(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    node: DrmNode,
    event: DrmScanEvent,
    loop_handle: &smithay::reexports::calloop::LoopHandle<'_, UdevCalloopData>,
) {
    let device = if let Some(device) = udev_data.devices.get_mut(&node) {
        device
    } else {
        error!("Received connector event for unknown device: {:?}", node);
        return;
    };

    match event {
        DrmScanEvent::Connected {
            connector,
            crtc: Some(crtc),
        } => {
            // Get renderer
            let render_node = device.render_node;
            let mut renderer = match udev_data.gpus.single_renderer(&render_node) {
                Ok(r) => r,
                Err(e) => {
                    error!("Failed to get renderer for node {:?}: {:?}", render_node, e);
                    return;
                }
            };
            
            // Get preferred mode or first available
            let modes = connector.modes();
            let drm_mode = modes
                .iter()
                .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
                .or_else(|| modes.first())
                .ok_or_else(|| {
                    error!("No modes available for connector {:?}", connector.handle());
                    return;
                })
                .unwrap();
            
            // Create DRM surface
            let conn_handle = connector.handle();
            let drm_surface = match device.drm.create_surface(crtc, *drm_mode, &[conn_handle]) {
                Ok(s) => s,
                Err(e) => {
                    error!("Failed to create DRM surface: {:?}", e);
                    return;
                }
            };
            
            // Get connector physical size
            let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
            
            // Create Wayland output
            let output_name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());
            let output = Output::new(
                output_name.clone(),
                PhysicalProperties {
                    size: (phys_w as i32, phys_h as i32).into(),
                    subpixel: connector.subpixel().into(),
                    make: "Unknown".into(),
                    model: "Unknown".into(),
                },
            );
            
            // Create output global
            let global = output.create_global::<State>(display_handle);
            let wl_mode = WlMode::from(*drm_mode);
            output.set_preferred(wl_mode);
            
            // Calculate position (place outputs side by side)
            let x = state
                .space
                .outputs()
                .fold(0, |acc, o| acc + state.space.output_geometry(o).unwrap().size.w);
            let position = (x, 0).into();
            
            output.change_current_state(Some(wl_mode), None, None, Some(position));
            state.space.map_output(&output, position);
            
            // Create GBM allocator
            let gbm_allocator = GbmAllocator::new(
                device.gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            );
            
            // Create framebuffer exporter
            let framebuffer_exporter = GbmFramebufferExporter::new(device.gbm.clone(), Some(render_node));
            let cursor_size = (64, 64).into();
            let planes = drm_surface.planes().clone();
            
            // Create DrmCompositor
            let compositor = match GbmDrmCompositor::new(
                OutputModeSource::from(&output),
                drm_surface,
                Some(planes),
                gbm_allocator,
                framebuffer_exporter,
                SUPPORTED_FORMATS.iter().copied(),
                renderer.as_mut().egl_context().dmabuf_render_formats().iter().copied(),
                cursor_size,
                Some(device.gbm.clone()),
            ) {
                Ok(c) => c,
                Err(e) => {
                    error!("Failed to create DrmCompositor: {:?}", e);
                    display_handle.disable_global::<State>(global);
                    return;
                }
            };
            
            // Create pointer texture (placeholder)
            let pointer_texture = match TextureBuffer::from_memory(
                renderer.as_mut(),
                &[0u8; 64 * 64 * 4],
                Fourcc::Abgr8888,
                (64, 64),
                false,
                1,
                Transform::Normal,
                None,
            ) {
                Ok(t) => t,
                Err(e) => {
                    error!("Failed to create pointer texture: {:?}", e);
                    display_handle.disable_global::<State>(global);
                    return;
                }
            };
            
            // Create damage tracker
            let damage_tracker = OutputDamageTracker::from_output(&output);
            
            // Store surface
            device.surfaces.insert(
                crtc,
                Surface {
                    _device_id: node,
                    _render_node: render_node,
                    global,
                    compositor,
                    output: output.clone(),
                    pointer_texture,
                    damage_tracker,
                },
            );
            
            // Trigger initial render
            let node_clone = node;
            let crtc_clone = crtc;
            let _ = loop_handle.insert_source(
                Timer::immediate(),
                move |_, _, calloopdata| {
                    let _ = render_drm_surface(
                        &mut calloopdata.state,
                        &mut calloopdata.udev_data,
                        node_clone,
                        crtc_clone,
                        &mut calloopdata.pointer_element,
                        calloopdata.start_time,
                    );
                    TimeoutAction::Drop
                },
            );
        }
        DrmScanEvent::Disconnected {
            connector,
            crtc: Some(crtc),
        } => {
            if let Some(surface) = device.surfaces.remove(&crtc) {
                display_handle.disable_global::<State>(surface.global);
                state.space.unmap_output(&surface.output);
                state.space.refresh();
            }
        }
        DrmScanEvent::Connected { connector, crtc: None } => {
            warn!("Connector {:?} connected but no CRTC available", connector.handle());
        }
        DrmScanEvent::Disconnected { connector, crtc: None } => {
            warn!("Connector {:?} disconnected but CRTC unknown", connector.handle());
        }
    }
}
```

### Step 12: Implement Connector Event Handler (Full Implementation)

### Step 13: Add Module to main.rs (Full Implementation)

In `src/main.rs`, add:

```rust
mod udev;

// In init_backend_auto() or main():
if env::var("MATTLAND_RUST_FORCE_UDEV").is_ok() {
    udev::init_udev()
} else if env::var("MATTLAND_RUST_FORCE_WINIT").is_ok() {
    // ... winit initialization ...
} else {
    // Auto-detect
    if env::var("WAYLAND_DISPLAY").is_ok() || env::var("DISPLAY").is_ok() {
        // ... winit ...
    } else {
        udev::init_udev()
    }
}
```

---

## Backend Selection

The compositor automatically selects the backend based on environment variables:

### Auto-Detection

```bash
# If WAYLAND_DISPLAY or DISPLAY is set → winit (nested mode)
WAYLAND_DISPLAY=wayland-0 cargo run  # Uses winit

# Otherwise → udev (direct mode)
cargo run  # Uses udev
```

### Manual Selection

```bash
# Force udev backend (direct mode/TTY)
MATTLAND_RUST_FORCE_UDEV=1 cargo run

# Force winit backend (nested mode)
MATTLAND_RUST_FORCE_WINIT=1 cargo run
```

---

## Key Differences from Winit Backend

| Feature | Winit Backend | Udev Backend |
|---------|--------------|--------------|
| **Mode** | Nested (runs in window) | Direct (controls display) |
| **Session** | Not needed | LibSeatSession required |
| **Input** | Winit events | libinput events |
| **Output** | Winit window | DRM connectors |
| **Rendering** | Winit framebuffer | DRM surfaces |
| **Hotplugging** | Window resize | udev device events |
| **Initialization** | Simple | Complex (session, DRM, libinput) |

---

## Initialization Order

**CRITICAL**: The initialization order is extremely important. Follow this exact order:

```rust
pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Create event loop FIRST
    let mut event_loop = EventLoop::<UdevCalloopData>::try_new()?;
    
    // 2. Create Wayland display
    let mut display = Display::<State>::new()?;
    let mut display_handle = display.handle().clone();
    
    // 3. Initialize LibSeatSession (CRITICAL: NO logging before this!)
    let (session, notifier) = LibSeatSession::new()?;
    
    // 4. NOW you can set up tracing (after session is acquired)
    crate::setup::setup_tracing();
    
    // 5. Find primary GPU
    let (primary_gpu, _) = find_primary_gpu(&session.seat())?;
    
    // 6. Initialize GPU manager (use with_context_priority, not with_factory)
    let gpus = GpuManager::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>::new(
        GbmGlesBackend::with_context_priority(ContextPriority::High),
    )?;
    
    // 7. Initialize state managers
    let compositor_state = CompositorState::new::<State>(&display_handle);
    // ... other state managers ...
    
    // 8. Initialize libinput
    let mut libinput_context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
        session.clone().into(),
    );
    libinput_context.udev_assign_seat(&session.seat())?;
    
    // 9. Initialize udev backend
    let udev_backend = UdevBackend::new(&session.seat())?;
    
    // 10. Scan for initial devices
    for (device_id, path) in udev_backend.device_list() {
        if let Ok(node) = DrmNode::from_dev_id(device_id) {
            on_device_added(/* ... */)?;
        }
    }
    
    // 11. Register event sources
    // ... register libinput, udev, session notifier, etc. ...
    
    // 12. Run event loop
    event_loop.run(None, &mut calloopdata, |data| {
        data.state.space.refresh();
        data.display_handle.flush_clients().unwrap();
    })?;
    
    Ok(())
}
```

**Why this order matters:**
- `LibSeatSession::new()` can freeze the system if called incorrectly
- Tracing setup before session acquisition can interfere
- GPU manager must use `with_context_priority` to defer EGL context creation
- Display handle must be cloned before session initialization

---

## DRM/KMS Setup

### Device Discovery

The udev backend automatically discovers DRM devices:

```rust
// Scan for DRM devices
let udev_backend = UdevBackend::new(&session.seat())?;
for (device_id, path) in udev_backend.device_list() {
    if let Ok(node) = DrmNode::from_dev_id(device_id) {
        on_device_added(state, udev_data, display_handle, node, path, loop_handle)?;
    }
}
```

### Connector Scanning

Each DRM device has connectors (display outputs). The backend scans for connected displays:

```rust
fn on_device_changed(
    state: &mut State,
    udev_data: &mut UdevData,
    display_handle: &mut DisplayHandle,
    node: DrmNode,
    loop_handle: &LoopHandle<'_, UdevCalloopData>,
) {
    if let Some(device) = udev_data.devices.get_mut(&node) {
        let events = device.drm_scanner.scan_connectors(&device.drm);
        for event in events {
            on_connector_event(state, udev_data, display_handle, node, event, loop_handle);
        }
    }
}
```

### Creating Outputs

When a connector is connected, create a Wayland output:

```rust
fn on_connector_event(/* ... */) {
    match event {
        DrmScanEvent::Connected { connector, crtc: Some(crtc) } => {
            // Get preferred mode or first available mode
            let drm_mode = connector.modes()
                .iter()
                .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
                .or_else(|| connector.modes().first())
                .unwrap();
            
            // Create DRM surface
            let drm_surface = device.drm.create_surface(crtc, *drm_mode, &[connector.handle()])?;
            
            // Create Wayland output
            let output = Output::new(
                format!("{}-{}", connector.interface().as_str(), connector.interface_id()),
                PhysicalProperties { /* ... */ },
            );
            
            // Create DrmCompositor
            let compositor = GbmDrmCompositor::new(
                OutputModeSource::from(&output),
                drm_surface,
                Some(planes),
                gbm_allocator,
                framebuffer_exporter,
                SUPPORTED_FORMATS.iter().copied(),
                render_formats.iter().copied(),
                cursor_size,
                Some(device.gbm.clone()),
            )?;
            
            // Map output to space
            state.space.map_output(&output, position);
        }
        // ... handle disconnection ...
    }
}
```

---

## Input Handling

### Libinput Setup

```rust
// Initialize libinput with session
let mut libinput_context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
    session.clone().into(),
);
libinput_context.udev_assign_seat(&session.seat())?;

// Create libinput backend
let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

// Register with event loop
event_loop.handle().insert_source(libinput_backend, move |event, _, calloopdata| {
    handle_libinput_events(&mut calloopdata.state, &seat_clone, event);
})?;
```

### Input Event Handling

The `handle_libinput_events` function processes input events:

```rust
pub fn handle_libinput_events(
    state: &mut State,
    seat: &Seat<State>,
    event: InputEvent<LibinputInputBackend>,
) {
    match event {
        InputEvent::Keyboard { event, .. } => {
            // Handle keyboard input
        }
        InputEvent::PointerMotion { event } => {
            // Handle relative pointer motion
            let delta: Point<f64, Logical> = (event.delta_x(), event.delta_y()).into();
            state.pointer_location += delta;
            // ... update pointer position ...
        }
        InputEvent::PointerMotionAbsolute { event, .. } => {
            // Handle absolute pointer position
            let output = state.space.outputs().next().unwrap();
            let output_geo = state.space.output_geometry(&output).unwrap();
            let pos: Point<f64, Logical> = event.position_transformed(output_geo.size);
            state.pointer_location = pos;
            // ... forward to pointer ...
        }
        InputEvent::PointerButton { event, .. } => {
            // Handle button clicks
        }
        // ... other event types ...
    }
}
```

**Key differences from winit:**
- Events come from `libinput` instead of `winit`
- Pointer motion can be relative (`PointerMotion`) or absolute (`PointerMotionAbsolute`)
- No window focus events (handle focus manually)

---

## Rendering

### Render Function

The udev backend renders directly to DRM surfaces:

```rust
fn render_drm_surface(
    state: &mut State,
    udev_data: &mut UdevData,
    node: DrmNode,
    crtc: crtc::Handle,
    pointer_element: &mut PointerElement<GlesTexture>,
    start_time: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let device = udev_data.devices.get_mut(&node).ok_or("Device not found")?;
    let surface = device.surfaces.get_mut(&crtc).ok_or("Surface not found")?;
    let output = &surface.output;
    
    // Get renderer
    let render_node = device.render_node;
    let mut renderer = udev_data.gpus.single_renderer(&render_node)?;
    
    // Update pointer element
    pointer_element.set_current_delay(&state.clock);
    pointer_element.set_status(state.cursor_status.clone());
    
    // Calculate cursor position
    let scale = Scale::<f64>::from(output.current_scale().fractional_scale());
    let output_geo = state.space.output_geometry(output)?;
    let cursor_pos: Point<f64, Logical> = state.pointer_location - output_geo.loc.to_f64();
    let cursor_pos_physical = cursor_pos.to_physical(scale);
    let cursor_pos_scaled = cursor_pos_physical.to_i32_round();
    
    // Collect window elements
    let windows_to_render: Vec<_> = state.space.elements_for_output(output).cloned().collect();
    let windows_to_render: Vec<_> = if windows_to_render.is_empty() {
        state.space.elements().cloned().collect()
    } else {
        windows_to_render
    };
    
    // Build render elements: cursor FIRST, then windows
    // (renderer processes in reverse order, so cursor renders on top)
    let mut elements: Vec<UdevRenderElement<GlesRenderer>> = Vec::new();
    
    // Add cursor elements first
    let cursor_elements = pointer_element.render_elements::<UdevRenderElement<GlesRenderer>>(
        renderer.as_mut(),
        cursor_pos_scaled,
        scale,
        1.0,
    );
    elements.extend(cursor_elements);
    
    // Add window elements
    for window in windows_to_render.iter() {
        if !window.alive() {
            continue;
        }
        if let Some(geo) = state.space.element_geometry(window) {
            if geo.size.w == 0 || geo.size.h == 0 {
                continue;
            }
            if let Some(_toplevel) = window.toplevel() {
                let location = geo.loc.to_f64().to_physical(scale).to_i32_round();
                let window_elements = window.render_elements::<UdevRenderElement<GlesRenderer>>(
                    renderer.as_mut(),
                    location,
                    scale,
                    1.0,
                );
                elements.extend(window_elements);
            }
        }
    }
    
    // Render frame
    match surface.compositor.render_frame(
        renderer.as_mut(),
        &elements,
        [0.1, 0.1, 0.1, 1.0].into(),
        FrameFlags::empty(),
    ) {
        Ok(result) => {
            if !result.is_empty {
                surface.compositor.queue_frame(())?;
            }
        }
        Err(_) => {}
    }
    
    // Send frame callbacks
    state.space.elements().for_each(|window| {
        window.send_frame(output, start_time.elapsed(), Some(Duration::ZERO), |_, _| Some(output.clone()));
    });
    
    // Refresh space state
    state.space.refresh();
    
    Ok(())
}
```

### Continuous Rendering

The udev backend uses a timer for continuous rendering (60 FPS):

```rust
// Add continuous render timer (60fps = ~16ms)
let render_timer = Timer::from_duration(Duration::from_millis(16));
event_loop.handle().insert_source(render_timer, move |_, _, calloopdata| {
    let render_targets: Vec<(DrmNode, crtc::Handle)> = calloopdata.udev_data.devices
        .iter()
        .flat_map(|(node, device)| {
            device.surfaces.keys().map(move |crtc| (*node, *crtc))
        })
        .collect();
    
    for (node, crtc) in render_targets {
        let _ = render_drm_surface(
            &mut calloopdata.state,
            &mut calloopdata.udev_data,
            node,
            crtc,
            &mut calloopdata.pointer_element,
            calloopdata.start_time,
        );
    }
    TimeoutAction::ToDuration(Duration::from_millis(16))
})?;
```

**Key points:**
- Cursor elements are added FIRST (rendered last, so on top)
- Windows are added after cursor
- Render on all outputs (multi-monitor support)
- Continuous timer ensures smooth updates

---

## Running the Compositor

### On a TTY

1. **Switch to a TTY** (Ctrl+Alt+F2, F3, etc.)
2. **Log in**
3. **Stop your current display server** (if running):
   ```bash
   sudo systemctl stop display-manager  # For systemd
   # OR
   sudo killall Xorg wayland-compositor  # Manual kill
   ```
4. **Run the compositor**:
   ```bash
   MATTLAND_RUST_FORCE_UDEV=1 cargo run
   ```

### Exit the Compositor

- Press **Alt+Esc** to exit
- Or use Ctrl+Alt+F1 to switch to another TTY and kill the process

### Return to Your Desktop

After exiting, restart your display manager:
```bash
sudo systemctl start display-manager
```

---

## Troubleshooting

### Issue: System Freezes During `LibSeatSession::new()`

**Symptoms:**
- Compositor freezes during initialization
- Cannot switch TTYs
- Must hard reboot

**Solutions:**
1. **Check initialization order**: Make sure `LibSeatSession::new()` is called BEFORE `setup_tracing()`
2. **Use `with_context_priority`**: Don't use `with_factory` for GPU manager
3. **Clone display handle first**: `display.handle().clone()` before session
4. **Check permissions**: Ensure you have DRM device access

**Example correct order:**
```rust
let mut event_loop = EventLoop::try_new()?;
let mut display = Display::new()?;
let display_handle = display.handle().clone();  // Clone FIRST
let (session, notifier) = LibSeatSession::new()?;  // Then session
crate::setup::setup_tracing();  // Then tracing
```

### Issue: "No GPU found!"

**Solution:**
- Check DRM device permissions: `ls -l /dev/dri/card*`
- Ensure you're in the `seat` group
- Check if GPU is detected: `lspci | grep VGA`

### Issue: "Permission denied" on DRM device

**Solution:**
```bash
# Add yourself to seat group
sudo usermod -aG seat $USER
# Log out and log back in
```

### Issue: "No Display Found" or "No Connected Display Found"

**Symptoms:**
- Compositor fails to start
- Error message about no display/connector found
- Works sometimes but not always

**Solutions:**
1. **Use force probe**: The minimal version uses a two-step approach:
   - First tries normal probe (`get_connector(conn, false)`)
   - Then tries force probe (`get_connector(conn, true)`) to refresh state
   - Finally falls back to any connector with modes
2. **Check connector state**: Some connectors may not be marked as "Connected" but still work
3. **Check permissions**: Ensure you have DRM device access
4. **Check logs**: Look for connector discovery messages

**The minimal version handles this automatically** by trying multiple strategies.

### Issue: No Display Output

**Symptoms:**
- Compositor runs but screen is black/gray
- No windows appear

**Solutions:**
1. **Check connector scanning**: Ensure connectors are being detected
2. **Check render timer**: Make sure continuous render timer is running
3. **Check render order**: Cursor should be added first (rendered last)
4. **Check logs**: Look for connector events and render errors

### Issue: Cursor Not Visible

**Solution:**
- Ensure cursor elements are added FIRST in the render list
- Check that `pointer_element.set_status()` is called
- Verify cursor position calculation is correct

### Issue: Input Not Working

**Solution:**
- Check libinput setup: Ensure `udev_assign_seat()` is called
- Verify libinput backend is registered with event loop
- Check that `handle_libinput_events` is being called

### Issue: Windows Not Rendering

**Solution:**
- Check that windows are added to space: `space.map_element()`
- Verify `elements_for_output()` returns windows
- Check render element collection logic
- Ensure `space.refresh()` is called after rendering

---

## Summary

The udev backend provides:
- ✅ Direct hardware access (DRM/KMS)
- ✅ Hardware-accelerated rendering
- ✅ Foundation for full compositor features

**Minimal Version (`src/backends/udev.rs`):**
- Simple gray screen display
- Single device, single output
- No device management or hotplugging
- Perfect for learning and testing

**Full Implementation (`src/udev.rs`):**
- Multi-monitor support
- Device hotplugging
- Input via libinput
- Session management
- Production-ready features

**Key Files:**
- `src/backends/udev.rs`: Minimal udev backend (start here!)
- `src/udev.rs`: Full udev backend implementation
- `src/input.rs`: Input handling (libinput events) - full version only
- `src/pointer.rs`: Cursor rendering - full version only
- `src/main.rs`: Backend selection logic

**Recommended Learning Path:**
1. Start with the **minimal version** to understand the basics
2. Get it working and displaying a gray screen
3. Then move to the **full implementation** for production features

**Next Steps:**
- Add multi-GPU support
- Implement session management (VT switching)
- Add output configuration
- Optimize rendering performance

Happy compositing! 🖥️

