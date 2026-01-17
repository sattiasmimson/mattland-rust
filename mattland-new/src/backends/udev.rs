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

pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {

    

    let (mut session, _notifier) = LibSeatSession::new()?;
    let seat = session.seat();
    
    tracing::info!("Initializing udev backend...");
    
    let mut gpus = GpuManager::<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>::new(
        GbmGlesBackend::default(),
    )?;
    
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
    
    // Step 4: Find connected connector (try force probe if needed, fallback to any connector with modes)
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
    
    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));
    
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
    
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let mut display = Display::<()>::new()?;
    
    // Step 8: Setup wayland socket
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
    
    // debug exit
    event_loop.handle().insert_source(
        Timer::from_deadline(std::time::Instant::now() + Duration::from_secs(5)),
        |_, _, _| {
            tracing::info!("5 seconds elapsed, exiting...");
            std::process::exit(0);
        }
    )?;
    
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
    
    event_loop.run(None, &mut data, |data| {
        data.display.dispatch_clients(&mut ()).ok();
        data.display.flush_clients().ok();
    })?;
    
    Ok(())
}
