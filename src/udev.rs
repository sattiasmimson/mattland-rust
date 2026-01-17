// Udev backend for direct mode (TTY) compositor

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use smithay::{
    backend::{
        allocator::{
            dmabuf::Dmabuf,
            gbm::{self, GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{
            self,
            compositor::{DrmCompositor, FrameFlags},
            exporter::gbm::GbmFramebufferExporter,
            DrmDevice, DrmDeviceFd, DrmNode, NodeType,
        },
        egl::{EGLDevice, EGLDisplay, context::ContextPriority},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            element::{
                surface::WaylandSurfaceRenderElement,
                texture::TextureBuffer,
                AsRenderElements,
            },
            gles::{GlesRenderer, GlesTexture},
            multigpu::{gbm::GbmGlesBackend, GpuManager},
            ImportAll, Renderer,
            Color32F,
        },
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{self, UdevBackend, UdevEvent},
    },
    delegate_dmabuf,
    desktop::Window,
    backend::renderer::damage::OutputDamageTracker,
    output::{Mode as WlMode, Output, OutputModeSource, PhysicalProperties},
    reexports::{
        calloop::{
            EventLoop, RegistrationToken,
        },
        drm::control::{connector, crtc, ModeTypeFlags},
        input::Libinput,
        rustix::fs::OFlags,
        wayland_server::{
            backend::GlobalId,
            Display, DisplayHandle,
        },
    },
    utils::{DeviceFd, IsAlive, Logical, Point, Scale, Transform},
    wayland::{
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        socket::ListeningSocketSource,
    },
    render_elements,
};

use crate::states::{ClientData, State, TilingLayout};
use crate::input::handle_libinput_events;
use crate::pointer::{PointerElement, PointerRenderElement};
use crate::floating::FloatingManager;
use std::sync::Arc;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use tracing::{error, info, warn};
use smithay::reexports::calloop::timer::{Timer, TimeoutAction};
use smithay::reexports::calloop::{generic::Generic, Interest, Mode as CalloopMode, PostAction};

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

render_elements! {
    pub UdevRenderElement<R> where
        R: ImportAll + Renderer;
    Surface=WaylandSurfaceRenderElement<R>,
    Pointer=PointerRenderElement<R>,
}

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

pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop = EventLoop::<UdevCalloopData>::try_new()?;
    let mut display = Display::<State>::new()?;
    let mut display_handle = display.handle().clone();

    let (session, notifier) = match LibSeatSession::new() {
        Ok(ret) => ret,
        Err(err) => {
            eprintln!("Could not initialize a session: {}", err);
            return Err(format!("Failed to initialize session: {}", err).into());
        }
    };
    
    crate::setup::setup_tracing();
    
    let dh = display.handle();
    let (primary_gpu, _) = find_primary_gpu(&session.seat())?;
    info!("Using {} as primary GPU", primary_gpu);

    let gpus = GpuManager::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>::new(
        GbmGlesBackend::with_context_priority(ContextPriority::High),
    )
    .map_err(|e| format!("Failed to initialize GPU manager: {:?}", e))?;

    let compositor_state = smithay::wayland::compositor::CompositorState::new::<State>(&dh);
    let shm_state = smithay::wayland::shm::ShmState::new::<State>(&dh, vec![]);
    let output_manager_state = smithay::wayland::output::OutputManagerState::new();
    let xdg_shell_state = smithay::wayland::shell::xdg::XdgShellState::new::<State>(&dh);
    let mut seat_state = smithay::input::SeatState::<State>::new();
    let space = smithay::desktop::Space::<Window>::default();
    let data_device_state =
        smithay::wayland::selection::data_device::DataDeviceState::new::<State>(&dh);

    let mut seat = seat_state.new_wl_seat(&dh, "mattland-rust_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();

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
        floating: FloatingManager::new(),
    };

    let mut udev_data = UdevData {
        session,
        primary_gpu,
        gpus,
        devices: HashMap::new(),
        dmabuf_state: None,
    };

    let mut libinput_context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
        udev_data.session.clone().into(),
    );
    libinput_context
        .udev_assign_seat(&udev_data.session.seat())
        .map_err(|e| format!("Failed to assign seat to libinput: {:?}", e))?;

    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

    let seat_clone = seat.clone();
    event_loop
        .handle()
        .insert_source(libinput_backend, move |event, _, calloopdata| {
            handle_libinput_events(&mut calloopdata.state, &seat_clone, event);
        })
        .map_err(|e| format!("Failed to register libinput backend: {:?}", e))?;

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

    let udev_backend = UdevBackend::new(&udev_data.session.seat())
        .map_err(|e| format!("Failed to initialize udev backend: {:?}", e))?;

    let loop_handle = event_loop.handle();
    for (device_id, path) in udev_backend.device_list() {
        if let Ok(node) = DrmNode::from_dev_id(device_id) {
            on_device_added(&mut state, &mut udev_data, &mut display_handle, node, path.to_owned(), &loop_handle)?;
        }
    }

    let loop_handle_for_udev = event_loop.handle();
    event_loop
        .handle()
        .insert_source(udev_backend, move |event, _, calloopdata| {
            on_udev_event(&mut calloopdata.state, &mut calloopdata.udev_data, &mut calloopdata.display_handle, event, &loop_handle_for_udev);
        })
        .map_err(|e| format!("Failed to register udev backend: {:?}", e))?;

    let dmabuf_formats = vec![];
    let default_feedback = DmabufFeedbackBuilder::new(udev_data.primary_gpu.dev_id(), dmabuf_formats)
        .build()
        .map_err(|e| format!("Failed to build dmabuf feedback: {:?}", e))?;
    let mut dmabuf_state = DmabufState::new();
    let global = dmabuf_state.create_global_with_default_feedback::<State>(&display_handle, &default_feedback);
    udev_data.dmabuf_state = Some((dmabuf_state, global));

    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();

    event_loop.handle().insert_source(socket, |stream, _, data| {
        match data.display
            .handle()
            .insert_client(stream, Arc::new(ClientData::default()))
        {
            Ok(_) => {
                tracing::info!("[CLIENT] New client connected");
            }
            Err(e) => {
                tracing::error!("[CLIENT] Failed to insert client: {:?}", e);
            }
        }
    })?;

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

    let mut renderer_for_pointer = udev_data
        .gpus
        .single_renderer(&udev_data.primary_gpu)
        .map_err(|e| format!("Failed to get renderer for pointer: {:?}", e))?;
    let pointer_element = PointerElement::new(renderer_for_pointer.as_mut());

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

    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    info!("Wayland compositor ready on {}", socket_name.to_string_lossy());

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
    
    event_loop.run(None, &mut calloopdata, |data| {
        data.state.space.refresh();
        data.display_handle.flush_clients().unwrap();
    })?;

    Ok(())
}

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
    let fd = udev_data
        .session
        .open(
            &path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|e| format!("Failed to open device {}: {:?}", path.display(), e))?;

    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = drm::DrmDevice::new(fd, false)
        .map_err(|e| format!("Failed to create DRM device: {:?}", e))?;

    let gbm = gbm::GbmDevice::new(drm.device_fd().clone())
        .map_err(|e| format!("Failed to create GBM device: {:?}", e))?;

    let render_node = match EGLDevice::device_for_display(unsafe { &EGLDisplay::new(gbm.clone()).unwrap() })
        .ok()
        .and_then(|x| x.try_get_render_node().ok().flatten())
    {
        Some(node) => node,
        None => node,
    };

    udev_data
        .gpus
        .as_mut()
        .add_node(render_node, gbm.clone())
        .map_err(|e| format!("Failed to add node to GPU manager: {:?}", e))?;

    let registration_token = loop_handle
        .insert_source(drm_notifier, move |event, meta, calloopdata| {
            on_drm_event(calloopdata, node, event, meta);
        })
        .map_err(|e| format!("Failed to register DRM notifier: {:?}", e))?;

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
    
    let render_node = device.render_node;
    let mut renderer = udev_data
        .gpus
        .single_renderer(&render_node)
        .map_err(|e| format!("Failed to get renderer: {:?}", e))?;
    
    pointer_element.set_current_delay(&state.clock);
    pointer_element.set_status(state.cursor_status.clone());
    
    let fractional = output.current_scale().fractional_scale();
    let scale = Scale::<f64>::from(fractional);
    let output_geo = state.space.output_geometry(output).ok_or("Output not in space")?;
    let cursor_pos: Point<f64, Logical> = state.pointer_location - output_geo.loc.to_f64();
    let cursor_pos_physical: Point<f64, smithay::utils::Physical> = cursor_pos.to_physical(scale);
    
    let windows_to_render: Vec<_> = state.space.elements_for_output(output).cloned().collect();
    let mut windows_to_render: Vec<_> = if windows_to_render.is_empty() {
        state.space.elements().cloned().collect()
    } else {
        windows_to_render
    };
    
    // Reverse window order: space.elements() returns bottom-to-top z-order
    // Renderer processes elements in reverse, so we reverse here to get correct z-order
    // (focused/topmost windows should be rendered last so they appear on top)
    windows_to_render.reverse();
    
    // Collect all window elements first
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
    
    // Get cursor elements separately
    let cursor_pos_scaled = cursor_pos_physical.to_i32_round();
    let cursor_elements = pointer_element.render_elements::<UdevRenderElement<GlesRenderer>>(
        renderer.as_mut(),
        cursor_pos_scaled,
        scale,
        1.0,
    );
    
    // Build final elements list: cursor first, then windows
    // The renderer processes elements in reverse order, so cursor will be on top
    let mut elements = cursor_elements;
    elements.extend(window_elements);
    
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
    
    state.space.elements().for_each(|window| {
        window.send_frame(
            output,
            start_time.elapsed(),
            Some(Duration::ZERO),
            |_, _| Some(output.clone()),
        );
    });
    
    state.space.refresh();
    Ok(())
}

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
            let render_node = device.render_node;
            let mut renderer = match udev_data.gpus.single_renderer(&render_node) {
                Ok(r) => r,
                Err(e) => {
                    error!("Failed to get renderer for node {:?}: {:?}", render_node, e);
                    return;
                }
            };
            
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
            
            let conn_handle = connector.handle();
            let drm_surface = match device.drm.create_surface(crtc, *drm_mode, &[conn_handle]) {
                Ok(s) => s,
                Err(e) => {
                    error!("Failed to create DRM surface: {:?}", e);
                    return;
                }
            };
            
            let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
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
            
            let global = output.create_global::<State>(display_handle);
            let wl_mode = WlMode::from(*drm_mode);
            output.set_preferred(wl_mode);
            
            let x = state
                .space
                .outputs()
                .fold(0, |acc, o| acc + state.space.output_geometry(o).unwrap().size.w);
            let position = (x, 0).into();
            
            output.change_current_state(Some(wl_mode), None, None, Some(position));
            state.space.map_output(&output, position);
            
            let gbm_allocator = GbmAllocator::new(
                device.gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            );
            
            let framebuffer_exporter = GbmFramebufferExporter::new(device.gbm.clone(), Some(render_node));
            let cursor_size = (64, 64).into();
            let planes = drm_surface.planes().clone();
            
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
            
            let damage_tracker = OutputDamageTracker::from_output(&output);
            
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
