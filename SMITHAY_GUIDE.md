# Building a Wayland Compositor with Smithay - Complete Step-by-Step Guide

This guide walks you through building a functional Wayland compositor using Smithay 0.7.0, from scratch to a working compositor that can display windows and handle input.

## Table of Contents

1. [What is Smithay?](#what-is-smithay)
2. [Project Setup](#project-setup)
3. [Step 1: Basic Setup and Logging](#step-1-basic-setup-and-logging)
4. [Step 2: Getting a Gray Window](#step-2-getting-a-gray-window)
5. [Step 3: Creating the Wayland Display](#step-3-creating-the-wayland-display)
6. [Step 4: Setting Up State Management](#step-4-setting-up-state-management)
7. [Step 5: Accepting Client Connections](#step-5-accepting-client-connections)
8. [Step 6: Creating Outputs](#step-6-creating-outputs)
9. [Step 7: Implementing the Rendering Loop](#step-7-implementing-the-rendering-loop)
10. [Step 8: Handling Input](#step-8-handling-input)
11. [Step 9: Organizing the Code](#step-9-organizing-the-code)
12. [Step 10: Implementing Tiling Windows](#step-10-implementing-tiling-windows)
13. [Running Your Compositor](#running-your-compositor)
14. [Common Issues and Solutions](#common-issues-and-solutions)
15. [Additional Resources](#additional-resources)

---

## What is Smithay?

**Smithay** is a high-level Rust framework for building Wayland compositors. It provides:

- **Wayland Protocol Implementation**: Handles all Wayland protocol details automatically
- **State Management**: Built-in state managers for compositor, output, input, etc.
- **Rendering Backends**: Support for winit (nested), DRM (direct), X11
- **Input Handling**: Keyboard, pointer, touch input management
- **Window Management**: Desktop abstractions like `Space` and `Window`
- **Event Loop Integration**: Works seamlessly with `calloop`

**Why Smithay?**
- Less boilerplate than using `wayland-server` directly
- Handles complex protocol details automatically
- Production-ready abstractions
- Active development and good documentation

**What We'll Build:**
A functional Wayland compositor that:
- Accepts Wayland client connections
- Displays windows in a winit window (nested mode)
- Handles keyboard input
- Renders at 60 FPS
- Supports automatic tiling window layout (master-stack)
- Manages window state

**Backend Options:**
- **Winit Backend** (this guide): Nested mode - runs in a window on your existing desktop
- **Udev Backend** ([UDEV_GUIDE.md](UDEV_GUIDE.md)): Direct mode - runs directly on hardware (TTY). The udev guide starts with a minimal version (gray screen) and builds up to the full implementation.

---

## Project Setup

### Step 1: Create the Project

```bash
cargo new mattland-rust
cd mattland-rust
```

### Step 2: Add Dependencies

Edit `Cargo.toml`:

```toml
[package]
name = "mattland-rust"
version = "0.1.0"
edition = "2024"

[dependencies]
smithay = "=0.7.0"
tracing = "0.1.44"
tracing-subscriber = "0.3.22"
libc = "0.2"
```

**What each dependency does:**
- `smithay`: The main compositor framework
- `tracing` + `tracing-subscriber`: Structured logging
- `libc`: For file descriptor operations

---

## Step 1: Basic Setup and Logging

### Create `src/setup.rs`

```rust
use tracing::Level;
use tracing_subscriber::FmtSubscriber;

pub fn setup_tracing() {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)
        .expect("Failed to set tracing subscriber");
}
```

**What this does:**
- Sets up structured logging with `tracing`
- `Level::INFO` shows info, warn, and error messages (not debug/trace spam)
- `FmtSubscriber` formats logs nicely with timestamps

### Update `src/main.rs`

```rust
mod setup;

use crate::setup::setup_tracing;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting compositor...");
    Ok(())
}
```

**Test it:**
```bash
cargo run
```

You should see: `Starting compositor...`

---

## Step 2: Getting a Gray Window

**Goal:** Let's get a window to appear and stay open with a gray background. This gives us immediate visual feedback and a foundation to build on!

**Note:** This step shows the **basic winit backend setup**. For a minimal standalone winit backend (like `mattland-new/src/backends/winit.rs`), see the implementation below. For the **udev backend** (direct mode/TTY), see [UDEV_GUIDE.md](UDEV_GUIDE.md).

### Update `src/main.rs`

```rust
mod setup;

use std::time::Duration;

use crate::setup::setup_tracing;
use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer,
        },
        winit,
    },
    desktop::{space::render_output, Space, Window},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        timer::{TimeoutAction, Timer},
        EventLoop,
    },
    utils::Transform,
};

struct Data {
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage_tracker: OutputDamageTracker,
    space: Space<Window>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting...");
    
    // Initialize winit backend - this creates a window!
    let (backend, _winit_loop) = winit::init::<GlesRenderer>().unwrap();
    let size = backend.window_size();
    tracing::info!("Window size: {}x{}", size.w, size.h);

    // Create a minimal output (needed for render_output)
    let mode = Mode {
        size,
        refresh: 60_000,
    };
    let physical_properties = PhysicalProperties {
        size: (0, 0).into(),
        subpixel: Subpixel::Unknown,
        make: "mattland".into(),
        model: "Winit".into(),
    };
    let output = Output::new("winit".to_string(), physical_properties);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );

    // Create empty space and damage tracker
    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));

    // Create event loop
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let mut data = Data {
        backend,
        output,
        damage_tracker,
        space,
    };

    // Register timer for rendering loop
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        // Render with empty space - just clears to gray
        {
            let (renderer, mut framebuffer) = data.backend.bind().unwrap();
            render_output::<_, WaylandSurfaceRenderElement<GlesRenderer>, _, _>(
                &data.output,
                renderer,
                &mut framebuffer,
                1.0,
                0, // age
                [&data.space], // empty space
                &[], // no custom elements
                &mut data.damage_tracker,
                [0.3, 0.3, 0.3, 1.0], // gray clear color
            )
            .unwrap();
            // framebuffer and renderer are dropped here
        }
        data.backend.submit(None).unwrap();

        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;

    tracing::info!("Window should be visible now. Close it to exit.");

    // Run the event loop
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

**What's happening:**
- `winit::init::<GlesRenderer>()`: Creates a winit window with OpenGL ES renderer
- `Output`: Represents a display (needed for rendering)
- `Space<Window>`: Manages window layout (empty for now)
- `OutputDamageTracker`: Tracks what needs to be redrawn (for efficiency)
- `EventLoop`: Keeps the window open and processes events
- `Timer`: Triggers rendering at 60 FPS
- `render_output()`: Renders the space (with empty space, just clears to gray)

**Test it:**
```bash
cargo run
```

You should see a gray window that stays open! This confirms:
- ✅ Winit backend is working
- ✅ Event loop is running
- ✅ Rendering loop is working
- ✅ Window stays open until you close it

**Key Concepts:**
- **Backend**: The rendering backend (winit for nested mode)
- **Output**: Represents a display/monitor
- **Space**: Manages window layout (currently empty)
- **Event Loop**: Processes events and keeps the program running
- **Rendering Loop**: Continuously draws frames (60 FPS)

**Minimal Winit Backend:**
The code above shows the basic winit setup. For a minimal standalone version (similar to `mattland-new/src/backends/winit.rs`), you can extract just the winit initialization, output creation, and render loop into a separate function. The key difference is that the minimal version doesn't include Wayland display setup - it's just a window that renders a gray screen.

**For Direct Mode (TTY):**
If you want to run your compositor directly on hardware instead of in a window, see **[UDEV_GUIDE.md](UDEV_GUIDE.md)** for the udev backend implementation. The udev guide starts with a minimal version (gray screen) and then builds up to the full implementation.

---

## Step 3: Creating the Wayland Display

Now let's add the Wayland display. The `Display` is the core Wayland server object that manages all protocol communication.

### Create `src/states.rs`

First, we need a minimal `State` struct:

```rust
// Minimal state for now - we'll expand this later
pub struct State;
```

### Update `src/main.rs`

```rust
mod setup;
mod states;

use crate::setup::setup_tracing;
use smithay::reexports::wayland_server::Display;
use crate::states::State;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting compositor...");
    
    // Create Wayland display directly
    let _display = Display::<State>::new()?;
    tracing::info!("Wayland display created");
    
    // Initialize winit backend
    let (_backend, _winit_loop) = smithay::backend::winit::init::<smithay::backend::renderer::gles::GlesRenderer>()
        .expect("Failed to initialize winit backend");
    
    tracing::info!("Display and window created!");
    
    std::thread::sleep(std::time::Duration::from_secs(2));
    
    Ok(())
}
```

**What's happening:**
- `Display::<State>::new()`: Creates a new Wayland display
- `State` is a type parameter - we'll expand it as we add features
- The display manages Wayland protocol communication

**Test it:**
```bash
cargo run
```

You should see both the window and log messages about the display being created.

---

## Step 4: Setting Up State Management

**Goal:** Before we can accept Wayland clients, we need to set up state management. Let's create a `State` struct and add the necessary state managers.

### Step 4a: Create Minimal State

### Create `src/states.rs`

```rust
// Minimal state - we'll expand this step by step
pub struct State;
```

### Update `src/main.rs` to add the Wayland display:

Add the `mod states;` declaration and `Display` import, then add `display` to the `Data` struct:

```rust
mod setup;
mod states; // Add this

use std::time::Duration;

use crate::setup::setup_tracing;
use crate::states::State; // Add this
use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer,
        },
        winit,
    },
    desktop::{space::render_output, Space, Window},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        timer::{TimeoutAction, Timer},
        EventLoop,
    },
    reexports::wayland_server::Display, // Add this
    utils::Transform,
};

struct Data {
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage_tracker: OutputDamageTracker,
    space: Space<Window>,
    display: Display<State>, // Add this field
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting...");
    
    // Create Wayland display (add this at the start)
    let display = Display::<State>::new()?;
    let _dh = display.handle(); // We'll use this later
    
    // Initialize winit backend - this creates a window!
    let (backend, _winit_loop) = winit::init::<GlesRenderer>().unwrap();
    let size = backend.window_size();
    tracing::info!("Window size: {}x{}", size.w, size.h);

    // Create a minimal output (needed for render_output)
    let mode = Mode {
        size,
        refresh: 60_000,
    };
    let physical_properties = PhysicalProperties {
        size: (0, 0).into(),
        subpixel: Subpixel::Unknown,
        make: "mattland".into(),
        model: "Winit".into(),
    };
    let output = Output::new("winit".to_string(), physical_properties);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );

    // Create empty space and damage tracker
    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));
    
    // Create event loop
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let mut data = Data {
        backend,
        output,
        damage_tracker,
        space,
        display, // Add display here
    };

    // Register timer for rendering loop
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        // Render with empty space - just clears to gray
        {
            let (renderer, mut framebuffer) = data.backend.bind().unwrap();
            render_output::<_, WaylandSurfaceRenderElement<GlesRenderer>, _, _>(
                &data.output,
                renderer,
                &mut framebuffer,
                1.0,
                0, // age
                [&data.space], // empty space
                &[], // no custom elements
                &mut data.damage_tracker,
                [0.3, 0.3, 0.3, 1.0], // gray clear color
            )
            .unwrap();
            // framebuffer and renderer are dropped here
        }
        data.backend.submit(None).unwrap();

        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;

    tracing::info!("Window should be visible now. Close it to exit.");

    // Run the event loop
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

**What's happening:**
- We add the Wayland `Display` alongside the existing window setup
- The `Display` is added to the `Data` struct so it's available in the event loop
- Everything else from Step 2 stays the same

**Test it:**
```bash
cargo run
```

Should still work - you should still see the gray window, but now we also have a Wayland display ready!

### Step 4b: Adding Basic State Managers

**Goal:** Add the essential state managers one at a time. We'll start with just what we need to get started.

### Add Compositor State

First, let's add the compositor state (handles surfaces):

```rust
// src/states.rs
use smithay::wayland::compositor::CompositorState;

pub struct State {
    pub compositor_state: CompositorState,
}
```

### Update `src/main.rs` to initialize it:

```rust
mod setup;
mod states;

use std::time::Duration;

use crate::setup::setup_tracing;
use crate::states::State;
use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer,
        },
        winit,
    },
    desktop::{space::render_output, Space, Window},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        timer::{TimeoutAction, Timer},
        EventLoop,
    },
    reexports::wayland_server::Display,
    utils::Transform,
};

struct Data {
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage_tracker: OutputDamageTracker,
    space: Space<Window>,
    display: Display<State>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting...");
    
    // Create Wayland display
    let display = Display::<State>::new()?;
    let dh = display.handle();
    
    // Initialize compositor state
    let compositor_state = smithay::wayland::compositor::CompositorState::new::<State>(&dh);
    
    // Create state (we'll use it later)
    let _state = State {
        compositor_state,
    };
    
    // Initialize winit backend - this creates a window!
    let (backend, _winit_loop) = winit::init::<GlesRenderer>().unwrap();
    let size = backend.window_size();
    tracing::info!("Window size: {}x{}", size.w, size.h);

    // Create a minimal output (needed for render_output)
    let mode = Mode {
        size,
        refresh: 60_000,
    };
    let physical_properties = PhysicalProperties {
        size: (0, 0).into(),
        subpixel: Subpixel::Unknown,
        make: "mattland".into(),
        model: "Winit".into(),
    };
    let output = Output::new("winit".to_string(), physical_properties);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );

    // Create empty space and damage tracker
    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));

    // Create event loop
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let mut data = Data {
        backend,
        output,
        damage_tracker,
        space,
        display,
    };

    // Register timer for rendering loop
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        // Render with empty space - just clears to gray
        {
            let (renderer, mut framebuffer) = data.backend.bind().unwrap();
            render_output::<_, WaylandSurfaceRenderElement<GlesRenderer>, _, _>(
                &data.output,
                renderer,
                &mut framebuffer,
                1.0,
                0, // age
                [&data.space], // empty space
                &[], // no custom elements
                &mut data.damage_tracker,
                [0.3, 0.3, 0.3, 1.0], // gray clear color
            )
            .unwrap();
            // framebuffer and renderer are dropped here
        }
        data.backend.submit(None).unwrap();

        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;

    tracing::info!("Window should be visible now. Close it to exit.");

    // Run the event loop
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

**What's happening:**
- We create the compositor state using the display handle
- We create a `State` instance (we'll use it later when we add trait implementations)
- All the window rendering code from Step 2 stays the same

**Test it:**
```bash
cargo run
```

Should still compile and run! The gray window should still appear.

### Add Required Trait Implementations

Now we need to implement the `CompositorHandler` trait. This is required for the compositor to work:

```rust
// src/states.rs
use smithay::{
    delegate_compositor,
    reexports::wayland_server::{
        backend,
        protocol::wl_surface::WlSurface,
        Client,
    },
    wayland::{
        compositor::{CompositorClientState, CompositorHandler, CompositorState},
    },
};

pub struct State {
    pub compositor_state: CompositorState,
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientData>().unwrap().compositor_state
    }

    fn commit(&mut self, _surface: &WlSurface) {
        // For now, do nothing - we'll add window handling later
    }
}
delegate_compositor!(State);

#[derive(Default)]
pub struct ClientData {
    pub compositor_state: CompositorClientState,
}

impl backend::ClientData for ClientData {}
```

**What this does:**
- `CompositorHandler`: Required trait for handling compositor protocol
- `delegate_compositor!`: Macro that implements the protocol handling automatically
- `ClientData`: Stores per-client data

**Test it:** Should compile! We're making progress.

---

## Step 4c: Adding More State Managers (Incrementally)

Now let's add the other state managers one by one. We'll add them as we need them.

### Add ShmState (for shared memory buffers)

```rust
// src/states.rs - add to State struct
pub struct State {
    pub compositor_state: CompositorState,
    pub shm_state: smithay::wayland::shm::ShmState,
}

// Add implementation
use smithay::{
    delegate_shm,
    wayland::shm::{ShmHandler, ShmState},
};

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}
delegate_shm!(State);
```

### Add XdgShellState (for desktop windows)

```rust
// Add to State struct
pub struct State {
    pub compositor_state: CompositorState,
    pub shm_state: smithay::wayland::shm::ShmState,
    pub xdg_shell_state: smithay::wayland::shell::xdg::XdgShellState,
}

// Add implementation (we'll add the handler methods later)
use smithay::{
    delegate_xdg_shell,
    wayland::shell::xdg::{XdgShellHandler, XdgShellState},
};

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, _surface: smithay::wayland::shell::xdg::ToplevelSurface) {
        tracing::info!("New window created!");
        // We'll handle this properly later
    }

    fn toplevel_destroyed(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface) {}
    fn new_popup(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::wayland::shell::xdg::PositionerState) {}
    fn move_request(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial) {}
    fn resize_request(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial, _: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge) {}
    fn grab(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial) {}
    fn reposition_request(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::wayland::shell::xdg::PositionerState, _: u32) {}
}
delegate_xdg_shell!(State);
```

Continue adding state managers incrementally, testing after each addition.

---

## Step 4d: Complete State Setup

Once you've added all the basic state managers incrementally, you'll have the full State struct. See the original Step 3 for the complete implementation with all trait handlers.

**Key Point:** The guide now breaks down into smaller, testable steps. You can:
1. ✅ Get a window to appear
2. ✅ Keep it open with event loop
3. ✅ Add state managers one by one
4. ✅ Test after each addition

This makes it much easier to debug and understand what each piece does!

```rust
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_shell,
    desktop::{Space, Window},
    input::{Seat, SeatHandler, SeatState},
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend,
            protocol::{wl_buffer, wl_output::WlOutput, wl_seat, wl_surface::WlSurface},
            Client,
        },
    },
    utils::Serial,
    wayland::{
        buffer::BufferHandler,
        compositor::{with_states, CompositorClientState, CompositorHandler, CompositorState},
        output::{OutputHandler, OutputManagerState},
        selection::{
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
            },
            SelectionHandler,
        },
        shm::{ShmHandler, ShmState},
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

// ... State struct ...

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientData>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);

        if let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false))
            .cloned()
        {
            window.on_commit();

            let initial_configure_sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .initial_configure_sent
            });

            if !initial_configure_sent {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.send_pending_configure();
                }
            }
        }
    }
}
delegate_compositor!(State);

impl ClientDndGrabHandler for State {}
impl ServerDndGrabHandler for State {}

impl SelectionHandler for State {
    type SelectionUserData = ();
}

impl DataDeviceHandler for State {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}
delegate_data_device!(State);

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &Seat<Self>, _: smithay::input::pointer::CursorImageStatus) {}

    fn focus_changed(&mut self, _: &Seat<Self>, _: Option<&WlSurface>) {}
}
delegate_seat!(State);

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}
delegate_shm!(State);

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window, (0, 0), false);
    }

    fn toplevel_destroyed(&mut self, _: ToplevelSurface) {}

    fn new_popup(&mut self, _: PopupSurface, _: PositionerState) {}

    fn move_request(
        &mut self,
        _: ToplevelSurface,
        _: wl_seat::WlSeat,
        _: Serial,
    ) {}

    fn resize_request(
        &mut self,
        _: ToplevelSurface,
        _: wl_seat::WlSeat,
        _: Serial,
        _: xdg_toplevel::ResizeEdge,
    ) {}

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}

    fn reposition_request(
        &mut self,
        _: PopupSurface,
        _: PositionerState,
        _: u32,
    ) {}
}
delegate_xdg_shell!(State);

impl OutputHandler for State {
    fn output_bound(&mut self, _output: Output, _wl_output: WlOutput) {}
}
delegate_output!(State);

#[derive(Default)]
pub struct ClientData {
    pub compositor_state: CompositorClientState,
}

impl backend::ClientData for ClientData {}
```

**What the delegates do:**
- `delegate_*!` macros automatically implement `GlobalDispatch` and `Dispatch` traits
- They handle Wayland protocol messages automatically
- You only need to implement the handler traits

**Key implementations:**
- `CompositorHandler::commit`: Called when a surface commits a new buffer
- `XdgShellHandler::new_toplevel`: Called when a client creates a window
- `SeatHandler`: Manages input focus

### Update `src/main.rs`

```rust
mod setup;
mod states;

use smithay::reexports::wayland_server::Display;
use crate::setup::setup_tracing;
use crate::states::State;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    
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
    // (We need seat_state to create the seat, but seat_state is moved into State)
    let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();
    
    let mut state = State {
        compositor_state,
        data_device_state,
        seat_state,
        shm_state,
        space,
        output_manager_state,
        xdg_shell_state,
        tiling_layout: TilingLayout::MasterStack,
    };
    
    tracing::info!("State initialized");
    
    Ok(())
}
```

**Important:** Note that we:
1. Create the seat **before** moving `seat_state` into the `State` struct (because `seat_state` is consumed by `new_wl_seat`)
2. Make `state` mutable (with `let mut state`) because we'll need to call methods on it that require mutable access (like `space.map_output()`)
3. Import `TilingLayout` from `crate::states` if using it: `use crate::states::TilingLayout;`

---

## Step 5: Accepting Client Connections

Clients connect via a Unix socket. We need to listen for connections.

### Update `src/main.rs`

```rust
use std::sync::Arc;
use smithay::{
    reexports::calloop::EventLoop,
    wayland::socket::ListeningSocketSource,
};
use crate::states::{ClientData, State};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... previous code ...
    
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();
    
    event_loop.handle().insert_source(socket, |stream, _, data| {
        data.display
            .handle()
            .insert_client(stream, Arc::new(ClientData::default()))
            .unwrap();
        tracing::info!("New client connected");
    })?;
    
    // Set WAYLAND_DISPLAY so clients can find us
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    tracing::info!("Wayland compositor ready on {}", socket_name.to_string_lossy());
    
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

**What's happening:**
- `ListeningSocketSource::new_auto()`: Creates a socket automatically (e.g., `wayland-0`)
- `insert_source`: Registers the socket with the event loop
- When a client connects, we call `insert_client` to add them
- `WAYLAND_DISPLAY` tells clients where to connect

### Dispatching Protocol Messages

We need to process Wayland protocol messages from clients:

```rust
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use smithay::reexports::calloop::{
    generic::Generic,
    Interest, Mode as CalloopMode, PostAction,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... previous code ...
    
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
    
    // ... rest of code ...
}
```

**What's happening:**
- `display.backend().poll_fd()`: Gets a file descriptor to poll
- We register it with the event loop
- When data is available, we call `dispatch_clients` to process messages

---

## Step 6: Creating Outputs

**Note:** We already created an output in Step 2 for the gray window. Now we need to integrate it with the Wayland display so clients can see it.

An `Output` represents a display. Clients need to know about outputs to position windows.

### Update `src/main.rs`

```rust
use smithay::{
    output::{Mode, Output, PhysicalProperties, Subpixel},
    utils::Transform,
};

struct Data {
    display: Display<State>,
    state: State,
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    winit: smithay::backend::winit::WinitEventLoop,
    output: Output,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... previous code ...
    
    let (backend, winit_loop) = winit::init::<GlesRenderer>().unwrap();
    let size = backend.window_size();
    
    let mode = Mode {
        size,
        refresh: 60_000, // 60 Hz
    };
    
    let physical_properties = PhysicalProperties {
        size: (0, 0).into(),
        subpixel: Subpixel::Unknown,
        make: "mattland".into(),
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
    
    let data = Data {
        display,
        state,
        backend,
        winit: winit_loop,
        output,
    };
    
    // ... rest of code ...
}
```

**What's happening:**
- `Output::new()`: Creates a new output
- `create_global()`: Makes it available to clients
- `change_current_state()`: Sets the mode, transform, location
- `Transform::Flipped180`: Needed for OpenGL coordinate system
- `space.map_output()`: Adds the output to the desktop space (requires mutable state)

---

## Step 7: Implementing the Rendering Loop

**Goal:** Now that we have an output and Wayland clients, let's update the rendering loop to actually render windows! We already have a rendering loop from Step 2, but now we need to render actual windows instead of just a gray background.

### Update `src/render.rs` (or create it if it doesn't exist)

```rust
use std::time::Duration;

use smithay::{
    backend::renderer::{
        damage::OutputDamageTracker,
        element::surface::WaylandSurfaceRenderElement,
        gles::GlesRenderer,
    },
    desktop::{space::render_output, Space, Window},
    output::Output,
};

pub fn render_frame(
    backend: &mut smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: &Output,
    space: &Space<Window>,
    damage_tracker: &mut OutputDamageTracker,
    start_time: std::time::Instant,
) {
    let age = 0;

    {
        let (renderer, mut framebuffer) = backend.bind().unwrap();

        render_output::<_, WaylandSurfaceRenderElement<GlesRenderer>, _, _>(
            output,
            renderer,
            &mut framebuffer,
            1.0, // alpha
            age, // buffer age for damage tracking
            [space],
            &[], // custom elements
            damage_tracker,
            [0.1, 0.1, 0.1, 1.0], // clear color (dark gray)
        )
        .unwrap();
        // framebuffer and renderer are dropped here, releasing the borrow on backend
    }

    backend.submit(None).unwrap();

    // Send frame callbacks to clients
    space.elements().for_each(|window| {
        window.send_frame(
            output,
            start_time.elapsed(),
            Some(Duration::ZERO),
            |_, _| Some(output.clone()),
        );
    });
}
```

**What's happening:**
- `backend.bind()`: Binds the renderer to the framebuffer (borrows backend mutably)
- `render_output()`: Renders all windows in the space
- The block scope ensures `framebuffer` and `renderer` are dropped before we call `backend.submit()`
- This is necessary because `framebuffer` holds a mutable borrow of `backend`, so we can't use `backend` again until it's dropped
- `damage_tracker`: Tracks what needs to be redrawn (efficiency)
- `backend.submit()`: Presents the frame
- `send_frame()`: Tells clients when to draw next frame

### Update `src/main.rs`

```rust
mod render;

use std::time::{Duration, Instant};
use smithay::{
    backend::renderer::damage::OutputDamageTracker,
    reexports::calloop::timer::{TimeoutAction, Timer},
};
use crate::render::render_frame;

struct Data {
    display: Display<State>,
    state: State,
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    winit: smithay::backend::winit::WinitEventLoop,
    output: Output,
    damage_tracker: OutputDamageTracker,
    start_time: Instant,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... previous code ...
    
    let damage_tracker = OutputDamageTracker::from_output(&output);
    let start_time = Instant::now();
    
    let mut data = Data {
        display,
        state,
        backend,
        winit: winit_loop,
        output,
        damage_tracker,
        start_time,
    };
    
    // ... socket and display setup ...
    
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        render_frame(
            &mut data.backend,
            &data.output,
            &data.state.space,
            &mut data.damage_tracker,
            data.start_time,
        );
        
        data.state.space.refresh();
        data.display.flush_clients().unwrap();
        
        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;
    
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

**What's happening:**
- `Timer::immediate()`: Creates a timer that fires immediately
- In the callback, we render a frame
- `space.refresh()`: Updates window positions, output enter/leave
- `flush_clients()`: Sends pending messages to clients
- `TimeoutAction::ToDuration(Duration::from_millis(16))`: Schedule next frame (~60 FPS)

---

## Step 8: Handling Input

We need to handle keyboard input. Winit provides input events.

### Create `src/input.rs`

```rust
use smithay::{
    backend::{
        input::{Event, InputEvent, KeyState, KeyboardKeyEvent},
        winit::WinitEvent,
    },
    input::{
        keyboard::{keysyms, FilterResult},
        Seat,
    },
    utils::SERIAL_COUNTER,
};

use crate::states::State;

pub fn handle_winit_events(
    winit: &mut smithay::backend::winit::WinitEventLoop,
    seat: &Seat<State>,
    state: &mut State,
) {
    winit.dispatch_new_events(|event| {
        if let WinitEvent::Input(event) = event {
            if let InputEvent::Keyboard { event } = event {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                let press_state = event.state();

                let action = seat.get_keyboard().unwrap().input::<u8, _>(
                    state,
                    event.key_code(),
                    press_state,
                    serial,
                    time,
                    |_, _, keysym| {
                        let sym = keysym.modified_sym();
                        // Only intercept on key press, not release
                        if press_state == KeyState::Pressed {
                            if sym == keysyms::KEY_t.into() || sym == keysyms::KEY_T.into() {
                                FilterResult::Intercept(1)
                            } else if sym == keysyms::KEY_q.into() || sym == keysyms::KEY_Q.into() {
                                FilterResult::Intercept(2)
                            } else if sym == keysyms::KEY_w.into() || sym == keysyms::KEY_W.into() {
                                FilterResult::Intercept(3)
                            } else {
                                FilterResult::Forward
                            }
                        } else {
                            FilterResult::Forward
                        }
                    },
                );

                // Only handle actions on key press, not release
                if press_state == KeyState::Pressed {
                    match action {
                        Some(1) => {
                            let _ = std::process::Command::new("alacritty").spawn();
                        }
                        Some(2) => {
                            std::process::exit(0);
                        }
                        Some(3) => {
                            let _ = std::process::Command::new("localsend").spawn();
                        }
                        _ => {}
                    }
                }
            }
        }
    });
}
```

**What's happening:**
- `winit.dispatch_new_events()`: Processes winit input events
- `seat.get_keyboard().input()`: Processes keyboard input
- `KeyState::Pressed`: We check for key press events only (not releases)
- The filter function intercepts specific keys (T, Q, W) only on press
- Actions spawn programs or exit

**Important:** We check `press_state == KeyState::Pressed` to avoid handling key releases. Without this check, actions would trigger twice (once on press, once on release).

### Update `src/main.rs`

```rust
mod input;

use smithay::input::Seat;
use crate::input::handle_winit_events;

struct Data {
    // ... previous fields ...
    seat: Seat<State>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ... previous code ...
    
    let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();
    
    // ... create data with seat ...
    
    let timer = Timer::immediate();
    event_loop.handle().insert_source(timer, move |_, _, data| {
        handle_winit_events(&mut data.winit, &data.seat, &mut data.state);
        
        render_frame(/* ... */);
        
        // ... rest ...
    })?;
    
    // ... rest ...
}
```

---

## Step 9: Organizing the Code

Let's separate output management into its own module.

### Create `src/output.rs`

```rust
use smithay::{
    backend::winit::WinitGraphicsBackend,
    backend::renderer::gles::GlesRenderer,
    output::{Mode, Output},
};

pub fn update_output_size_if_needed(
    backend: &WinitGraphicsBackend<GlesRenderer>,
    output: &Output,
) {
    let current_size = backend.window_size();
    let output_mode = output.current_mode();
    
    if let Some(mode) = output_mode {
        if mode.size != current_size {
            let new_mode = Mode {
                size: current_size,
                refresh: 60_000,
            };
            output.change_current_state(
                Some(new_mode),
                None,
                None,
                None,
            );
            output.set_preferred(new_mode);
            tracing::info!("Output resized to {}x{}", current_size.w, current_size.h);
        }
    }
}
```

**What this does:**
- Checks if the window resized
- Updates the output mode if needed
- Important for handling window decorations or user resizing

### Final `src/main.rs` Structure

```rust
mod input;
mod output;
mod render;
mod setup;
mod states;

use crate::input::handle_winit_events;
use crate::output::update_output_size_if_needed;
use crate::render::render_frame;
use crate::setup::setup_tracing;
use crate::states::{ClientData, State};

// ... Data struct ...

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    
    // Initialize event loop and display
    let mut event_loop = EventLoop::<Data>::try_new()?;
    let display = Display::<State>::new()?;
    let dh = display.handle();
    
    // Initialize state managers
    // ... create state ...
    
    // Create seat
    let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();
    
    // Create socket
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();
    
    // Initialize winit backend
    let (backend, winit_loop) = winit::init::<GlesRenderer>().unwrap();
    
    // Create output
    // ... create output ...
    
    // Create data
    let mut data = Data { /* ... */ };
    
    // Register socket
    event_loop.handle().insert_source(socket, |stream, _, data| {
        data.display
            .handle()
            .insert_client(stream, Arc::new(ClientData::default()))
            .unwrap();
        tracing::info!("New client connected");
    })?;
    
    // Register display poll fd
    // ... register poll fd ...
    
    // Register timer for rendering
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
        );
        data.state.space.refresh();
        data.display.flush_clients().unwrap();
        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;
    
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    tracing::info!("Wayland compositor ready on {}", socket_name.to_string_lossy());
    
    event_loop.run(None, &mut data, |_| {})?;
    
    Ok(())
}
```

---

## Running Your Compositor

### Build and Run

```bash
cargo run
```

You should see:
- A window appears (the compositor window)
- Log message: `Wayland compositor ready on wayland-X`

### Test with a Client

In another terminal:

```bash
WAYLAND_DISPLAY=wayland-X alacritty
```

Replace `wayland-X` with the socket name from the logs.

The terminal should appear in your compositor window!

### Keyboard Shortcuts

- **T**: Launch alacritty
- **Q**: Quit compositor
- **W**: Launch localsend
- **M**: Switch to master-stack layout
- **V**: Switch to vertical layout
- **Space**: Toggle between layouts

---

## Step 10: Implementing Tiling Windows

Now let's add automatic tiling window layout. We'll implement **two layouts**:
- **Master-Stack**: First window on left (master), rest stacked on right
- **Vertical**: All windows stacked vertically with equal width

**For a comprehensive guide with many more tiling layouts, see [TILING_GUIDE.md](TILING_GUIDE.md)**

### Update `src/states.rs`

Add the layout enum and `refresh_geometry` method to the `State` implementation:

```rust
/// Window tiling layout mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingLayout {
    /// Master-stack: First window on left (master), rest stacked on right
    MasterStack,
    /// Vertical: All windows stacked vertically, equal width
    Vertical,
}

pub struct State {
    // ... existing fields ...
    /// Current tiling layout mode
    pub tiling_layout: TilingLayout,
}

impl State {
    /// Refresh window geometry using the current tiling layout.
    /// 
    /// This function calculates positions and sizes for all windows based on the selected layout.
    /// How it works:
    /// 1. Gets the output (display) dimensions
    /// 2. Collects all windows (we need to clone because we iterate twice)
    /// 3. Calculates position and size for each window based on layout
    /// 4. Sends configure events to clients with new sizes
    /// 5. Repositions windows in the space
    pub fn refresh_geometry(&mut self) {
        let space = &mut self.space;

        // Get the first output available (the display we're rendering to)
        let output = match space.outputs().next().cloned() {
            Some(output) => output,
            None => {
                tracing::warn!("No output available for tiling");
                return;
            }
        };

        // Get the output's geometry (size and position)
        let output_geometry = match space.output_geometry(&output) {
            Some(geo) => geo,
            None => {
                tracing::warn!("Could not get output geometry");
                return;
            }
        };
        let output_width = output_geometry.size.w;
        let output_height = output_geometry.size.h;

        // Gap between windows in pixels (creates spacing for visual separation)
        let gap = 6;

        // Collect all windows into a vec because we need to iterate twice:
        // 1. First pass: Calculate new positions/sizes (read-only)
        // 2. Second pass: Apply them (space.map_element needs mutable access)
        let windows: Vec<_> = space.elements().cloned().collect();
        let elements_count = windows.len() as i32;

        // Store calculated positions and sizes before applying
        let mut resizes = vec![];

        // Calculate layout based on mode
        let layout = self.tiling_layout;
        match layout {
            TilingLayout::MasterStack => {
                Self::calculate_master_stack_layout(
                    &windows,
                    elements_count,
                    output_width,
                    output_height,
                    gap,
                    &mut resizes,
                );
            }
            TilingLayout::Vertical => {
                Self::calculate_vertical_layout(
                    &windows,
                    elements_count,
                    output_width,
                    output_height,
                    gap,
                    &mut resizes,
                );
            }
        }

        // Apply the calculated positions and sizes to all windows
        for (window, dimensions, position) in resizes {
            // Configure the window size using XDG toplevel's pending state
            // This tells the client what size it should be
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some(dimensions.into());
                });
                // Send configure event to client - client will resize itself
                toplevel.send_pending_configure();
            }

            // Move window to new position in the space
            space.map_element(window, position, false);
        }
    }

    /// Calculate master-stack layout (see TILING_GUIDE.md for details)
    fn calculate_master_stack_layout(/* ... */) { /* ... */ }
    
    /// Calculate vertical layout (see TILING_GUIDE.md for details)
    fn calculate_vertical_layout(/* ... */) { /* ... */ }

    /// Switch to a different tiling layout and refresh window geometry
    pub fn set_tiling_layout(&mut self, layout: TilingLayout) {
        if self.tiling_layout != layout {
            self.tiling_layout = layout;
            self.refresh_geometry();
            tracing::info!("Switched to {:?} layout", layout);
        }
    }

    /// Toggle between MasterStack and Vertical layouts
    pub fn toggle_tiling_layout(&mut self) {
        let new_layout = match self.tiling_layout {
            TilingLayout::MasterStack => TilingLayout::Vertical,
            TilingLayout::Vertical => TilingLayout::MasterStack,
        };
        self.set_tiling_layout(new_layout);
    }
}
```

**What this does:**
- Calculates positions and sizes for all windows based on selected layout
- **Master-Stack**: Master window (first) takes left half, rest stack on right
- **Vertical**: All windows stacked vertically with equal width
- Applies 6px gaps between windows
- Sends configure events to clients with new sizes

### Update `XdgShellHandler` Implementation

Modify the `new_toplevel` and `toplevel_destroyed` methods:

```rust
impl XdgShellHandler for State {
    // ... other methods ...

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window, (0, 0), false);
        
        // Resize and reposition all windows using tiling layout.
        self.refresh_geometry();
    }

    fn toplevel_destroyed(&mut self, _: ToplevelSurface) {
        // When a window is destroyed, re-tile the remaining windows.
        self.refresh_geometry();
    }
}
```

**What's happening:**
- When a new window is created, we tile all windows
- When a window is destroyed, we re-tile the remaining windows
- This keeps the layout consistent

**The Layouts:**

**Master-Stack:**
```
┌─────────────┬─────────┐
│             │ Window 2 │
│   Master    ├─────────┤
│   Window    │ Window 3 │
│             ├─────────┤
│             │ Window 4 │
└─────────────┴─────────┘
```

**Vertical:**
```
┌─────────────────────┐
│      Window 1       │
├─────────────────────┤
│      Window 2       │
├─────────────────────┤
│      Window 3       │
└─────────────────────┘
```

### Add Layout Switching to Input

Update `src/input.rs` to add keyboard shortcuts for switching layouts:

```rust
// Add to the filter function:
else if sym == keysyms::KEY_m.into() || sym == keysyms::KEY_M.into() {
    FilterResult::Intercept(4) // Switch to master-stack
} else if sym == keysyms::KEY_v.into() || sym == keysyms::KEY_V.into() {
    FilterResult::Intercept(5) // Switch to vertical
} else if sym == keysyms::KEY_space.into() {
    FilterResult::Intercept(6) // Toggle layout
}

// Add to the action handler:
Some(4) => {
    state.set_tiling_layout(TilingLayout::MasterStack);
}
Some(5) => {
    state.set_tiling_layout(TilingLayout::Vertical);
}
Some(6) => {
    state.toggle_tiling_layout();
}
```

**Keyboard Shortcuts:**
- **M**: Switch to master-stack layout
- **V**: Switch to vertical layout
- **Space**: Toggle between layouts

**Key API Methods:**
- `toplevel.with_pending_state()`: Sets window size in pending state
- `toplevel.send_pending_configure()`: Sends configure event to client
- `space.map_element()`: Repositions window in the space
- `set_tiling_layout()`: Switch to a specific layout
- `toggle_tiling_layout()`: Toggle between layouts

---

## Common Issues and Solutions

### Issue: "Display does not implement Debug"

**Solution:** Don't try to debug print `Display`. Use logging instead.

### Issue: "Window is upside down"

**Solution:** Use `Transform::Flipped180` when creating the output:

```rust
output.change_current_state(
    Some(mode),
    Some(Transform::Flipped180),
    None,
    Some((0, 0).into()),
);
```

### Issue: "Extra space at top of window"

**Solution:** Check if window resized and update output:

```rust
update_output_size_if_needed(&data.backend, &data.output);
```

### Issue: "Cannot borrow as mutable"

**Solution:** Make sure `data` is `mut`:

```rust
let mut data = Data { /* ... */ };
```

### Issue: "Window::new() is deprecated"

**Solution:** Use `Window::new_wayland_window()`:

```rust
let window = Window::new_wayland_window(surface);
```

### Issue: "toplevel() returns Option"

**Solution:** Handle the `Option`:

```rust
if let Some(toplevel) = window.toplevel() {
    toplevel.send_pending_configure();
}
```

### Issue: "Keys trigger actions twice"

**Solution:** Check for key press only, not release:

```rust
if press_state == KeyState::Pressed {
    // Handle action
}
```

**Why:** Without this check, both key press and release events trigger actions, causing double execution.

### Issue: "borrow of moved value: `seat_state`"

**Solution:** Create the seat **before** moving `seat_state` into the `State` struct:

```rust
let mut seat_state = smithay::input::SeatState::<State>::new();

// Create seat BEFORE moving seat_state into State
let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
seat.add_keyboard(Default::default(), 500, 500)?;
seat.add_pointer();

// Now move seat_state into State
let state = State {
    // ... other fields ...
    seat_state, // seat_state is moved here
    // ...
};
```

**Why:** `new_wl_seat()` consumes `seat_state`, so we need to use it before moving it into the `State` struct.

### Issue: "cannot borrow `backend` as mutable more than once" in render function

**Solution:** Use a block scope to drop the framebuffer before calling `backend.submit()`:

```rust
{
    let (renderer, mut framebuffer) = backend.bind().unwrap();
    // ... render ...
    // framebuffer and renderer are dropped here
}
backend.submit(None).unwrap();
```

**Why:** The `framebuffer` holds a mutable borrow of `backend`, so we can't use `backend` again until `framebuffer` is dropped.

### Issue: "cannot borrow `state.space` as mutable"

**Solution:** Make `state` mutable:

```rust
let mut state = State {
    // ... fields ...
};
state.space.map_output(&output, (0, 0));
```

**Why:** `map_output()` requires mutable access to the space.

---

## Next Steps

Now that you have a working compositor with tiling, you can:

1. **Window Focus**: Implement focus switching and visual indicators
2. **Window Management**: Implement move, resize, minimize
3. **Workspaces**: Multiple virtual desktops
4. **Layout Variants**: Monocle, grid, floating windows
5. **Pointer Input**: Mouse movement and clicks
6. **Cursor Rendering**: Show a cursor
7. **DRM Backend**: Run directly on hardware (not nested)
8. **Keyboard Shortcuts**: Add more shortcuts for window management

---

## Summary

You've built a functional Wayland compositor that:

- ✅ Accepts Wayland client connections
- ✅ Displays windows in a winit window
- ✅ Handles keyboard input (press events only)
- ✅ Renders at 60 FPS
- ✅ Manages window state
- ✅ Automatic tiling window layout (master-stack and vertical)
- ✅ Runtime layout switching via keyboard shortcuts

The code is organized into modules:
- `setup.rs`: Logging setup
- `states.rs`: State management and trait implementations
- `input.rs`: Input handling
- `render.rs`: Rendering logic
- `output.rs`: Output management
- `main.rs`: Initialization and event loop

**Key Concepts:**
- **Display**: Core Wayland server
- **State**: Holds all compositor state
- **Event Loop**: Processes events
- **Space**: Manages window layout
- **Output**: Represents a display
- **Seat**: Manages input devices

**Smithay provides:**
- Automatic protocol handling
- State managers
- Rendering backends
- Input abstraction
- Window management

Happy compositing! 🎉

---

## Additional Resources

### Tiling Layouts Guide

For a comprehensive guide on implementing various tiling window layouts, see **[TILING_GUIDE.md](TILING_GUIDE.md)**.

The tiling guide includes:
- **8 different layouts**: Master-Stack, Vertical, Horizontal, Monocle, Grid, Fibonacci, Spiral, Dwindle
- **Complete implementations** for each layout
- **Visual diagrams** showing how each layout works
- **Keyboard shortcuts** for switching layouts
- **Advanced features** like dynamic master ratio

### Udev Backend Guide

For running your compositor directly on hardware (not nested), see **[UDEV_GUIDE.md](UDEV_GUIDE.md)**.

The udev guide covers:
- **Minimal version first**: Simple gray screen (like winit, but for direct mode)
- **Full implementation**: Device management, hotplugging, input handling
- **Direct mode (TTY) compositor** setup
- **DRM/KMS** rendering
- **libinput** input handling
- **Session management** with libseat
- **Multi-monitor support**
- **Connector discovery** (force probe + fallback strategy)
- **Troubleshooting** common issues

**Recommended:** Start with the minimal version in the udev guide to understand the basics, then move to the full implementation when you need production features.

### Pointer Support Guide

For adding mouse/pointer support to your compositor, see **[POINTER_GUIDE.md](POINTER_GUIDE.md)**.

The pointer guide includes:
- **Cursor rendering** (X11 theme or custom surface)
- **Pointer motion** tracking (both winit and udev backends)
- **Button clicks** for window focus
- **Surface detection** under pointer
- **Backend-specific** implementations

### Other Guides

- **GUIDE_1.md**: Low-level Wayland compositor guide (using `wayland-server` directly)
- **GUIDE_2.md**: Intermediate compositor concepts
- **GUIDE_3.md**: Advanced compositor features

---

**Quick Links:**
- [TILING_GUIDE.md](TILING_GUIDE.md) - Comprehensive tiling layouts guide
- [UDEV_GUIDE.md](UDEV_GUIDE.md) - Direct mode (TTY) compositor guide
- [POINTER_GUIDE.md](POINTER_GUIDE.md) - Pointer/mouse support guide
- [Main Guide](#building-a-wayland-compositor-with-smithay---complete-step-by-step-guide) - Back to top

