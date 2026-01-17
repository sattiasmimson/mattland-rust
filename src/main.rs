mod floating;
mod input;
mod output;
mod pointer;
mod render;
mod setup;
mod states;
mod udev;

use std::env;

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::time::{Duration, Instant};

use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            gles::GlesRenderer,
        },
        winit,
    },
    input::Seat,
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        generic::Generic,
        timer::{TimeoutAction, Timer},
        EventLoop, Interest, Mode as CalloopMode, PostAction,
    },
    reexports::wayland_server::Display,
    utils::{Clock, Transform},
    wayland::socket::ListeningSocketSource,
};

use crate::floating::FloatingManager;
use crate::input::handle_winit_events;
use crate::output::update_output_size_if_needed;
use crate::pointer::PointerElement;
use crate::render::render_frame;
use crate::setup::setup_tracing;
use crate::states::{ClientData, State, TilingLayout};

struct Data {
    display: Display<State>,
    state: State,
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    winit: smithay::backend::winit::WinitEventLoop,
    output: Output,
    damage_tracker: OutputDamageTracker,
    start_time: Instant,
    seat: Seat<State>,
    pointer_element: PointerElement<smithay::backend::renderer::gles::GlesTexture>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Backend selection logic:
    // 1. MATTLAND_RUST_FORCE_UDEV=1: Force udev backend (direct mode/TTY)
    // 2. MATTLAND_RUST_FORCE_WINIT=1: Force winit backend (nested mode)
    // 3. Auto-detect:
    //    - If WAYLAND_DISPLAY or DISPLAY is set → winit (nested mode)
    //    - Otherwise → udev (direct mode/TTY)
    //
    // SAFETY: The udev backend can completely freeze the system during LibSeatSession::new().
    // When it freezes, you CANNOT switch TTYs and must hard reboot.
    // IMPORTANT: Do NOT call setup_tracing() before udev::init_udev() as it may interfere
    // with LibSeatSession::new(). Tracing will be set up inside init_udev() after the session is acquired.
    if env::var("MATTLAND_RUST_FORCE_UDEV").is_ok() {
        udev::init_udev()
    } else if env::var("MATTLAND_RUST_FORCE_WINIT").is_ok() {
        setup_tracing();
        tracing::info!("MATTLAND_RUST_FORCE_WINIT set - forcing winit backend (nested mode)");
        init_winit()
    } else {
        // Auto-detect based on environment
        if env::var("WAYLAND_DISPLAY").is_ok() || env::var("DISPLAY").is_ok() {
            setup_tracing();
            tracing::info!("Detected nested mode (WAYLAND_DISPLAY or DISPLAY set), using winit backend");
            init_winit()
        } else {
            udev::init_udev()
        }
    }
}

fn init_winit() -> Result<(), Box<dyn std::error::Error>> {
    // Create monotonic clock
    let clock: Clock<smithay::utils::Monotonic> = Clock::new();

    // Initialize event loop and display
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let display = Display::<State>::new()?;
    let dh = display.handle();

    // Initialize state managers
    let compositor_state = smithay::wayland::compositor::CompositorState::new::<State>(&dh);
    let shm_state = smithay::wayland::shm::ShmState::new::<State>(&dh, vec![]);
    let output_manager_state = smithay::wayland::output::OutputManagerState::new();
    let xdg_shell_state = smithay::wayland::shell::xdg::XdgShellState::new::<State>(&dh);
    let mut seat_state = smithay::input::SeatState::<State>::new();
    let space = smithay::desktop::Space::<smithay::desktop::Window>::default();
    let data_device_state = smithay::wayland::selection::data_device::DataDeviceState::new::<State>(&dh);

    // Create seat BEFORE moving seat_state into State
    let mut seat = seat_state.new_wl_seat(&dh, "mattland-rust_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();

    let mut state = State {
        clock,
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

    tracing::info!("State initialized");

    // Create socket for client connections
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();

    // Initialize winit backend
    let (mut backend, winit_loop) = winit::init::<GlesRenderer>().unwrap();
    let size = backend.window_size();
    tracing::info!("Window size: {}x{}", size.w, size.h);

    // Create output
    let mode = Mode {
        size,
        refresh: 60_000, // 60 Hz
    };

    let physical_properties = PhysicalProperties {
        size: (0, 0).into(),
        subpixel: Subpixel::Unknown,
        make: "mattland-rust".into(),
        model: "Winit".into(),
    };

    let output = Output::new("winit".to_string(), physical_properties);
    output.create_global::<State>(&dh);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180), // OpenGL coordinate system
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    // Note: state must be mutable to call map_output
    state.space.map_output(&output, (0, 0));

    // Create damage tracker
    let damage_tracker = OutputDamageTracker::from_output(&output);
    let start_time = Instant::now();

    // Initialize pointer element
    let pointer_element = PointerElement::new(backend.renderer());

    let mut data = Data {
        display,
        state,
        backend,
        winit: winit_loop,
        output,
        damage_tracker,
        start_time,
        seat,
        pointer_element,
    };

    // Register socket for client connections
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

    // Register display poll fd for protocol message dispatching
    let poll_fd = data.display.backend().poll_fd();
    let raw_fd = poll_fd.as_fd().as_raw_fd();
    let owned_fd = unsafe { OwnedFd::from_raw_fd(libc::dup(raw_fd)) };

    event_loop.handle().insert_source(
        Generic::new(owned_fd, Interest::READ, CalloopMode::Level),
        |_, _, data| {
            data.display.dispatch_clients(&mut data.state).unwrap();
            Ok(PostAction::Continue)
        },
    )?;

    // Register timer for rendering loop
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        update_output_size_if_needed(&data.backend, &data.output);
        handle_winit_events(&mut data.winit, &data.seat, &mut data.state);

        render_frame(
            &mut data.backend,
            &data.output,
            &data.state.space,
            &mut data.damage_tracker,
            data.start_time,
            &mut data.pointer_element,
            &data.state.clock,
            data.state.cursor_status.clone(),
            data.state.pointer_location,
        );

        data.state.space.refresh();
        data.display.flush_clients().unwrap();

        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;

    // Set WAYLAND_DISPLAY so clients can find us
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    tracing::info!("Wayland compositor ready on {}", socket_name.to_string_lossy());

    // Run the event loop
    event_loop.run(None, &mut data, |_| {})?;

    Ok(())
}

