# Adding Pointer Support to Your Smithay Compositor - Step-by-Step Guide

This guide walks you through adding mouse/pointer support to your compositor, including cursor rendering, pointer motion, and button clicks.

## Table of Contents

1. [Overview](#overview)
2. [Step 1: Add Dependencies](#step-1-add-dependencies)
3. [Step 2: Create Pointer Element Module](#step-2-create-pointer-element-module)
4. [Step 3: Add Pointer State to State Struct](#step-3-add-pointer-state-to-state-struct)
5. [Step 4: Update SeatHandler to Track Cursor Status](#step-4-update-seathandler-to-track-cursor-status)
6. [Step 5: Add Clock to State](#step-5-add-clock-to-state)
7. [Step 6: Handle Pointer Motion Events](#step-6-handle-pointer-motion-events)
8. [Step 7: Handle Pointer Button Events](#step-7-handle-pointer-button-events)
9. [Step 8: Update Rendering to Show Cursor](#step-8-update-rendering-to-show-cursor)
10. [Step 9: Initialize Pointer Element in Main](#step-9-initialize-pointer-element-in-main)
11. [Testing](#testing)

---

## Overview

**What we'll add:**
- ✅ Cursor rendering (animated X11 cursor theme)
- ✅ Pointer motion tracking
- ✅ Pointer button clicks (focus windows)
- ✅ Surface under pointer detection
- ✅ Window focus on click

**Key Concepts:**
- **PointerElement**: Renders the cursor (default theme or custom surface)
- **Pointer Motion**: Tracks mouse movement and finds surface under cursor
- **Pointer Buttons**: Handles clicks for window focus/activation
- **Cursor Status**: Tracks whether cursor is hidden, default, or custom surface

**Backend Differences:**
- **Winit Backend**: Provides `PointerMotionAbsolute` events (absolute positions)
- **Udev Backend**: Provides both `PointerMotion` (relative) and `PointerMotionAbsolute` (absolute) events via libinput

**InputEvent API:**
The `smithay::backend::input::InputEvent<B>` enum provides these pointer-related variants:
- `PointerMotion { event }`: Relative pointer motion (delta) - **Udev/libinput only**
- `PointerMotionAbsolute { event }`: Absolute pointer position - **Both backends**
- `PointerButton { event }`: Button press/release - **Both backends**
- `PointerAxis { event }`: Scroll/wheel events - **Both backends**

Each event type implements specific traits with methods like:
- `AbsolutePositionEvent::position_transformed()`: Convert to logical coordinates
- `PointerButtonEvent::button_code()`: Get button number
- `PointerButtonEvent::state()`: Get press/release state

---

## Step 1: Add Dependencies

### Update `Cargo.toml`

```toml
[dependencies]
smithay = "=0.7.0"
tracing = "0.1.44"
tracing-subscriber = "0.3.22"
libc = "0.2"
xcursor = "0.3"  # Add this for cursor theme loading
```

**What this does:**
- `xcursor`: Loads and parses X11 cursor themes (for default cursor)

---

## Step 2: Create Pointer Element Module

### Create `src/pointer.rs`

```rust
use smithay::{
    backend::{
        allocator::Fourcc,  // Add this for pixel format
        renderer::{
            element::{
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                texture::{TextureBuffer, TextureRenderElement},
                AsRenderElements,
            },
            ImportAll, ImportMem, Renderer, Texture,
        },
    },
    input::pointer::CursorImageStatus,
    render_elements,
    utils::{Clock, Monotonic, Physical, Point, Scale, Transform},
};
use std::{collections::BTreeMap, env::var, fs::File, io::Read, ops::Bound, time::Duration};
use xcursor::{parser::parse_xcursor, CursorTheme};

// PointerElement manages cursor rendering
pub struct PointerElement<T: Texture> {
    default: BTreeMap<u64, TextureBuffer<T>>,  // Animation frames keyed by cumulative delay
    total_delay: u64,  // Total animation duration
    current_delay: u64,  // Current position in animation
    status: CursorImageStatus,  // Hidden, Default, or Surface
}

impl<T: Texture> PointerElement<T> {
    pub fn new<R>(renderer: &mut R) -> Self
    where
        R: Renderer<TextureId = T> + ImportMem,
    {
        // Get the xcursor theme. For example there might be a light and dark theme of cursors.
        let theme = var("XCURSOR_THEME").ok().unwrap_or("default".into());

        // Get the xcursor size. The options are 24, 32, 48, 64, with the default normally being
        // 24px.
        let size = var("XCURSOR_SIZE")
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(24);

        // Load the theme and get the default cursor of that theme.
        let cursor_theme = CursorTheme::load(&theme);
        let cursor_path = cursor_theme.load_icon("default").unwrap();

        // Open the xcursor file and read the data.
        let mut cursor_file = File::open(&cursor_path).unwrap();
        let mut cursor_data = vec![];
        cursor_file.read_to_end(&mut cursor_data).unwrap();

        // Parse the data into xcursor::parser::Image structs.
        let cursor_images = parse_xcursor(&cursor_data)
            .unwrap()
            .into_iter()
            .filter(move |image| image.width == size as u32 && image.height == size as u32);

        // xcursor can contain an animation of a cursor (for example a cursor with a spinner).
        // Each image can contain a delay, the time period until showing the next image of the
        // cursor animation, the total delay from the start is used as the key.
        let mut default = BTreeMap::new();

        // Loop through the xcursor images and insert it into the BTreeMap.
        let mut total_delay = 0;
        for image in cursor_images {
            // u64 should be plenty of room to store the delay.
            total_delay += image.delay as u64;

            // Generates and binds textures in OpenGL since it is using GLES2.
            let texture = renderer
                .import_memory(
                    image.pixels_rgba.as_slice(),
                    Fourcc::Abgr8888,  // Pixel format (ABGR 8-bit per channel)
                    (size as i32, size as i32).into(),
                    false,
                )
                .unwrap();

            // A buffer that represents the texture and can be turned into a TextureRenderElement
            // which provides damage tracking. It can then be rendered as an element and stacked
            // on the output.
            let texture_buffer =
                TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);

            // Store with cumulative delay for animation
            default.insert(total_delay, texture_buffer);
        }

        Self {
            default,
            total_delay,
            current_delay: 0,
            status: smithay::input::pointer::CursorImageStatus::default_named(),
        }
    }

    /// Updates the current delay, meaning the current position in the xcursor animation. For
    /// example if the current delay is 30ms, then the cursor image that has 30ms worth of
    /// animation delay before it should be shown.
    pub fn set_current_delay(&mut self, clock: &Clock<Monotonic>) {
        let current_duration = Duration::from(clock.now());
        self.current_delay = self.total_delay % current_duration.as_millis() as u64;
    }

    /// Set cursor status (hidden, default, or custom surface)
    pub fn set_status(&mut self, status: CursorImageStatus) {
        self.status = status;
    }
}

// This macro combines the two possible elements into one, a WaylandSurfaceRenderElement which
// is provided by the client, or the TextureRenderElement which is the default cursor.
render_elements! {
    pub PointerRenderElement<R> where
        R: ImportAll + Renderer;
    Surface=WaylandSurfaceRenderElement<R>,
    Texture=TextureRenderElement<R::TextureId>,
}

// Implement the AsRenderElements which determines which of the elements should be rendered, the
// default cursor or the cursor provided by the client.
impl<T: Texture + Clone + 'static, R> AsRenderElements<R> for PointerElement<T>
where
    R: Renderer<TextureId = T> + ImportAll,
{
    type RenderElement = PointerRenderElement<R>;

    fn render_elements<E>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<E>
    where
        E: From<PointerRenderElement<R>>,
    {
        match &self.status {
            CursorImageStatus::Hidden => vec![], // Don't render if hidden
            CursorImageStatus::Named(_) => {
                // Find current animation frame for named cursor
                let texture = self
                    .default
                    .range((Bound::Included(self.current_delay), Bound::Unbounded))
                    .next()
                    .unwrap();

                // Create render element from texture
                let element =
                    PointerRenderElement::<R>::from(TextureRenderElement::from_texture_buffer(
                        location.to_f64(),
                        texture.1,
                        None,
                        None,
                        None,
                        smithay::backend::renderer::element::Kind::Unspecified,
                    ))
                    .into();

                vec![element]
            }
            _ if !matches!(self.status, smithay::input::pointer::CursorImageStatus::Hidden | smithay::input::pointer::CursorImageStatus::Surface(_)) => {
                // Find current animation frame based on delay
                let texture = self
                    .default
                    .range((Bound::Included(self.current_delay), Bound::Unbounded))
                    .next()
                    .unwrap();

                // Create render element from texture buffer
                let element =
                    PointerRenderElement::<R>::from(TextureRenderElement::from_texture_buffer(
                        location.to_f64(),
                        texture.1,
                        None,
                        None,
                        None,
                        smithay::backend::renderer::element::Kind::Unspecified,
                    ))
                    .into();

                vec![element]
            }
            CursorImageStatus::Surface(surface) => {
                // Return the elements from the surface provided by the client.
                render_elements_from_surface_tree(
                    renderer,
                    surface,
                    location,
                    scale,
                    alpha,
                    smithay::backend::renderer::element::Kind::Unspecified,
                )
                .into_iter()
                .map(E::from)
                .collect()
            }
        }
    }
}
```

**What this does:**
- `PointerElement`: Manages cursor rendering (default theme or custom surface)
- Loads X11 cursor theme from environment variables (`XCURSOR_THEME`, `XCURSOR_SIZE`)
- Supports animated cursors (multiple frames with delays, e.g., spinner cursors)
- Handles three cursor states: Hidden, Default (theme), Surface (client-provided)

**Key Concepts:**
- **Cursor Theme**: Can have light/dark variants (e.g., "Adwaita", "Bibata-Modern-Classic")
- **Cursor Size**: Typically 24px, but can be 32, 48, or 64px
- **Animation**: Xcursor files can contain multiple frames with delays between them
- **Cumulative Delay**: Each frame's delay is added to previous delays to create a timeline
- **Texture Buffer**: Wraps OpenGL texture for rendering with damage tracking

**Key Methods:**
- `new()`: 
  - Loads cursor theme and parses xcursor file
  - Filters images by requested size
  - Creates OpenGL textures for each animation frame
  - Stores frames in BTreeMap keyed by cumulative delay
- `set_current_delay()`: 
  - Updates current animation position based on clock
  - Uses modulo to loop animation continuously
  - Example: If delay is 30ms, shows frame that has 30ms+ of delay before it
- `set_status()`: Updates cursor status (hidden/default/surface)
- `render_elements()`: 
  - Returns appropriate render elements based on status
  - Default: Finds current animation frame and creates texture element
  - Surface: Renders client-provided cursor surface
  - Hidden: Returns empty vector

---

## Step 3: Add Pointer State to State Struct

### Update `src/states.rs`

Add imports:

```rust
use smithay::{
    // ... existing imports ...
    input::{pointer::CursorImageStatus, Seat, SeatHandler, SeatState},
    utils::{Clock, Logical, Monotonic, Point, Serial},
    // ... rest of imports ...
};
```

Add fields to `State` struct:

```rust
pub struct State {
    pub clock: Clock<Monotonic>,  // Add this
    pub compositor_state: CompositorState,
    pub data_device_state: DataDeviceState,
    pub seat_state: SeatState<Self>,
    pub shm_state: ShmState,
    pub space: Space<Window>,
    pub output_manager_state: OutputManagerState,
    pub xdg_shell_state: XdgShellState,
    pub tiling_layout: TilingLayout,
    pub cursor_status: CursorImageStatus,  // Add this
    pub pointer_location: Point<f64, Logical>,  // Add this
}
```

**What this does:**
- `clock`: Monotonic clock for cursor animation timing
- `cursor_status`: Tracks cursor state (hidden/default/surface)
- `pointer_location`: Current pointer position in logical coordinates

---

## Step 4: Update SeatHandler to Track Cursor Status

### Update `src/states.rs` - SeatHandler implementation

```rust
impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        // Update cursor status when client requests cursor change
        self.cursor_status = image;
    }

    fn focus_changed(&mut self, _: &Seat<Self>, _: Option<&WlSurface>) {}
}
delegate_seat!(State);
```

**What this does:**
- `seat_state()`: Required method that returns mutable reference to `SeatState`
- `cursor_image()`: Provided method (has default implementation) called when a client requests a cursor change
  - Receives `CursorImageStatus` which can be: `Hidden`, `Default`, or `Surface(surface)`
  - Updates `cursor_status` in state so rendering knows what to show
- `focus_changed()`: Provided method called when keyboard focus changes (optional to override)

**SeatHandler API Reference:**
- `SeatHandler` trait requires three associated types: `KeyboardFocus`, `PointerFocus`, `TouchFocus`
- Required method: `seat_state()` - must return `&mut SeatState<Self>`
- Provided methods (can override):
  - `cursor_image()`: Notified when client sets custom cursor
  - `focus_changed()`: Notified when keyboard focus changes
  - `led_state_changed()`: Notified when keyboard LED state changes

---

## Step 5: Add Clock to State

### Update `src/main.rs` - Initialize clock

```rust
use smithay::{
    // ... existing imports ...
    utils::{Clock, Monotonic, Transform},  // Add Clock, Monotonic
    // ... rest of imports ...
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting compositor...");

    // Create monotonic clock
    let clock: Clock<smithay::utils::Monotonic> = Clock::new();

    // ... rest of initialization ...

    let mut state = State {
        clock,  // Add this
        compositor_state,
        data_device_state,
        seat_state,
        shm_state,
        space,
        output_manager_state,
        xdg_shell_state,
        tiling_layout: TilingLayout::MasterStack,
        cursor_status: smithay::input::pointer::CursorImageStatus::default_named(),  // Add this
        pointer_location: (0.0, 0.0).into(),  // Add this
    };
    
    // ... rest of code ...
}
```

**What this does:**
- Creates a monotonic clock for cursor animation timing
- Initializes cursor status to default
- Initializes pointer location to (0, 0)

---

## Step 6: Handle Pointer Motion Events

### For Winit Backend

Update `src/input.rs` - `handle_winit_events()` function:

Add imports:

```rust
use smithay::{
    backend::{
        input::{
            AbsolutePositionEvent, ButtonState, Event, InputEvent, KeyState, KeyboardKeyEvent,
            PointerButtonEvent,  // Add this
        },
        winit::WinitEvent,
    },
    desktop::WindowSurfaceType,  // Add this
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{ButtonEvent, MotionEvent},  // Add ButtonEvent
        Seat,
    },
    utils::SERIAL_COUNTER,
};
```

Add pointer motion handling:

```rust
pub fn handle_winit_events(
    winit: &mut smithay::backend::winit::WinitEventLoop,
    seat: &Seat<State>,
    state: &mut State,
) {
    winit.dispatch_new_events(|event| {
        if let WinitEvent::Input(event) = event {
            // ... existing keyboard handling ...

            // Handle pointer motion events
            // Note: Winit backend provides PointerMotionAbsolute events
            // Use `ref event` to avoid moving the event
            if let InputEvent::PointerMotionAbsolute { ref event, .. } = event {
                // Get output and its geometry
                let output = state.space.outputs().next().unwrap();
                let output_geo = state.space.output_geometry(&output).unwrap();
                
                // Transform absolute position to logical coordinates
                // The event type implements AbsolutePositionEvent trait
                let pointer_location = event.position_transformed(output_geo.size);
                
                // Update pointer location in state
                state.pointer_location = pointer_location;

                let serial = SERIAL_COUNTER.next_serial();
                let pointer = seat.get_pointer().unwrap();

                // Find surface under pointer
                let surface_under_pointer = state
                    .space
                    .element_under(pointer_location)
                    .and_then(|(window, location)| {
                        window
                            .surface_under(
                                pointer_location - location.to_f64(),
                                WindowSurfaceType::ALL,
                            )
                            .map(|(s, p)| (s, (p + location).to_f64()))
                    });

                // Forward motion event to pointer
                pointer.motion(
                    state,
                    surface_under_pointer,
                    &MotionEvent {
                        location: pointer_location,
                        serial,
                        time: event.time_msec(),
                    },
                );
            }
        }
    });
}
```

### For Udev Backend

Update `src/input.rs` - `handle_libinput_events()` function:

The udev backend uses libinput, which provides both relative and absolute motion events:

```rust
pub fn handle_libinput_events(
    state: &mut State,
    seat: &Seat<State>,
    event: InputEvent<LibinputInputBackend>,
) {
    match event {
        // ... existing keyboard handling ...

        InputEvent::PointerMotion { event } => {
            // Relative pointer motion (delta from last position)
            let serial = SERIAL_COUNTER.next_serial();
            let delta: Point<f64, Logical> = (event.delta_x(), event.delta_y()).into();
            state.pointer_location += delta;

            // Clamp to screen limits
            if let Some(output) = state.space.outputs().next() {
                if let Some(output_geo) = state.space.output_geometry(&output) {
                    let (pos_x, pos_y) = state.pointer_location.into();
                    let (max_x, max_y) = output_geo.size.into();
                    let clamped_x = pos_x.max(0.0).min(max_x as f64);
                    let clamped_y = pos_y.max(0.0).min(max_y as f64);
                    state.pointer_location = (clamped_x, clamped_y).into();
                }
            }

            // Find surface under pointer
            let surface_under = state
                .space
                .element_under(state.pointer_location)
                .and_then(|(window, location)| {
                    window
                        .surface_under(
                            state.pointer_location - location.to_f64(),
                            WindowSurfaceType::ALL,
                        )
                        .map(|(s, p)| (s, (p + location).to_f64()))
                });

            if let Some(ptr) = seat.get_pointer() {
                ptr.motion(
                    state,
                    surface_under.clone(),
                    &MotionEvent {
                        location: state.pointer_location,
                        serial,
                        time: event.time_msec(),
                    },
                );

                ptr.relative_motion(
                    state,
                    surface_under,
                    &RelativeMotionEvent {
                        delta,
                        delta_unaccel: event.delta_unaccel(),
                        utime: event.time(),
                    },
                );
            }
        }
        InputEvent::PointerMotionAbsolute { event, .. } => {
            // Absolute pointer position (touchpads, tablets)
            let output = state.space.outputs().next().unwrap();
            let output_geo = state.space.output_geometry(&output).unwrap();
            let pos: Point<f64, Logical> = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();
            let serial = SERIAL_COUNTER.next_serial();

            // Clamp to screen limits
            let (pos_x, pos_y) = pos.into();
            let (max_x, max_y) = output_geo.size.into();
            let clamped_x = pos_x.max(0.0).min(max_x as f64);
            let clamped_y = pos_y.max(0.0).min(max_y as f64);
            state.pointer_location = (clamped_x, clamped_y).into();

            let pointer = seat.get_pointer().unwrap();

            // Find surface under pointer
            let surface_under = state
                .space
                .element_under(state.pointer_location)
                .and_then(|(window, location)| {
                    window
                        .surface_under(
                            state.pointer_location - location.to_f64(),
                            WindowSurfaceType::ALL,
                        )
                        .map(|(s, p)| (s, (p + location).to_f64()))
                });

            pointer.motion(
                state,
                surface_under,
                &MotionEvent {
                    location: state.pointer_location,
                    serial,
                    time: event.time_msec(),
                },
            );
        }
        // ... other event types ...
    }
}
```

**Key differences:**
- **Winit**: Only provides `PointerMotionAbsolute` events
- **Udev/libinput**: Provides both `PointerMotion` (relative) and `PointerMotionAbsolute` (absolute)
- **Relative motion**: Use `+=` to accumulate deltas
- **Absolute motion**: Use `position_transformed()` to convert coordinates

**What this does:**
- Handles `InputEvent::PointerMotionAbsolute` events from winit backend
- The event field implements `AbsolutePositionEvent` trait with `position_transformed()` method
- Transforms absolute position to logical coordinates
- Updates `pointer_location` in state
- Finds the surface under the pointer (if any)
- Forwards motion event to the pointer (notifies clients)

**Key Concepts:**
- `InputEvent::PointerMotionAbsolute`: Absolute pointer position event (winit provides these)
- `InputEvent::PointerMotion`: Relative pointer motion (delta from last position, less common with winit)
- `event.position_transformed()`: Converts absolute screen position to logical coordinates
- `space.element_under()`: Finds window at pointer location
- `window.surface_under()`: Finds specific surface within window
- `pointer.motion()`: Notifies clients about pointer movement

**API Reference:**
- `InputEvent<B>` enum has variants: `PointerMotion`, `PointerMotionAbsolute`, `PointerButton`, etc.
- Each variant contains an `event` field of the corresponding event type
- Event types implement traits like `AbsolutePositionEvent` with methods like `position_transformed()`

---

## Step 7: Handle Pointer Button Events

### For Winit Backend

Add button handling in `handle_winit_events()`:

```rust
            // Handle pointer button events
            if let InputEvent::PointerButton { event, .. } = event {
                let pointer = seat.get_pointer().unwrap();
                let keyboard = seat.get_keyboard().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                let button = event.button_code();
                let button_state = event.state();

                if ButtonState::Pressed == button_state {
                    // Find window under pointer
                    if let Some((window, _loc)) = state
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        // Raise window and set focus
                        state.space.raise_element(&window, true);
                        if let Some(toplevel) = window.toplevel() {
                            keyboard.set_focus(
                                state,
                                Some(toplevel.wl_surface().clone()),
                                serial,
                            );
                            
                            // Send configure to all windows
                            state.space.elements().for_each(|window| {
                                if let Some(toplevel) = window.toplevel() {
                                    toplevel.send_pending_configure();
                                }
                            });
                        }
                    } else {
                        // No window under pointer - unfocus all
                        state.space.elements().for_each(|window| {
                            if let Some(toplevel) = window.toplevel() {
                                use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
                                toplevel.with_pending_state(|state| {
                                    state.states.unset(xdg_toplevel::State::Activated);
                                });
                                toplevel.send_pending_configure();
                            }
                        });
                        keyboard.set_focus(state, None, serial);
                    }
                }

                // Forward button event to pointer
                pointer.button(
                    state,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time_msec(),
                    },
                );
            }
```

### For Udev Backend

Add button handling in `handle_libinput_events()`:

```rust
        InputEvent::PointerButton { event, .. } => {
            let pointer = seat.get_pointer().unwrap();
            let keyboard = seat.get_keyboard().unwrap();
            let serial = SERIAL_COUNTER.next_serial();
            let button = event.button_code();
            let button_state = event.state();

            if ButtonState::Pressed == button_state {
                // Find window under pointer and set focus
                if let Some((window, _loc)) = state
                    .space
                    .element_under(state.pointer_location)
                    .map(|(w, l)| (w.clone(), l))
                {
                    state.space.raise_element(&window, true);
                    if let Some(toplevel) = window.toplevel() {
                        keyboard.set_focus(
                            state,
                            Some(toplevel.wl_surface().clone()),
                            serial,
                        );
                        state.space.elements().for_each(|window| {
                            if let Some(toplevel) = window.toplevel() {
                                toplevel.send_pending_configure();
                            }
                        });
                    }
                } else {
                    // No window under pointer - unfocus all
                    state.space.elements().for_each(|window| {
                        if let Some(toplevel) = window.toplevel() {
                            use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
                            toplevel.with_pending_state(|state| {
                                state.states.unset(xdg_toplevel::State::Activated);
                            });
                            toplevel.send_pending_configure();
                        }
                    });
                    keyboard.set_focus(state, None, serial);
                }
            }

            pointer.button(
                state,
                &ButtonEvent {
                    button,
                    state: button_state,
                    serial,
                    time: event.time_msec(),
                },
            );
        }
```

**Note:** The button handling is identical for both backends - the difference is which function it's in (`handle_winit_events` vs `handle_libinput_events`).

**What this does:**
- Handles `InputEvent::PointerButton` events (press/release)
- The event field implements `PointerButtonEvent` trait with `button_code()` and `state()` methods
- On press: Finds window under pointer, raises it, and sets keyboard focus
- On click outside windows: Unfocuses all windows
- Forwards button events to clients

**Key Concepts:**
- `InputEvent::PointerButton`: Button press/release event
- `event.button_code()`: Gets the button number (left=272, right=273, middle=274, etc.)
- `event.state()`: Returns `ButtonState::Pressed` or `ButtonState::Released`
- `pointer.current_location()`: Gets current pointer position
- `space.raise_element()`: Brings window to front
- `keyboard.set_focus()`: Sets keyboard focus to a surface
- `toplevel.with_pending_state()`: Modifies window state (activated/deactivated)

**API Reference:**
- `InputEvent::PointerButton { event, .. }`: Button event variant
- `event.button_code()`: Returns button identifier (u32)
- `event.state()`: Returns `ButtonState` enum (Pressed/Released)
- `event.time_msec()`: Returns event timestamp

---

## Step 8: Update Rendering to Show Cursor

### For Winit Backend

Update `src/render.rs`:

Add imports:

```rust
use smithay::{
    backend::renderer::{
        damage::OutputDamageTracker,
        element::AsRenderElements,  // Add this
        gles::GlesRenderer,
    },
    desktop::{space::render_output, Space, Window},
    input::pointer::CursorImageStatus,  // Add this
    output::Output,
    utils::{Clock, Logical, Monotonic, Point, Scale},  // Add these
};
use crate::pointer::{PointerElement, PointerRenderElement};  // Add this
```

Update `render_frame()` function:

```rust
pub fn render_frame(
    backend: &mut smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: &Output,
    space: &Space<Window>,
    damage_tracker: &mut OutputDamageTracker,
    start_time: std::time::Instant,
    pointer_element: &mut PointerElement<smithay::backend::renderer::gles::GlesTexture>,  // Add this
    clock: &Clock<Monotonic>,  // Add this
    cursor_status: CursorImageStatus,  // Add this
    pointer_location: Point<f64, Logical>,  // Add this
) {
    let age = 0;

    // Update pointer element
    pointer_element.set_current_delay(clock);
    pointer_element.set_status(cursor_status);

    // Calculate cursor position
    let scale = Scale::from(output.current_scale().fractional_scale());
    let cursor_pos_scaled = pointer_location.to_physical(scale).to_i32_round();

    // Get cursor render elements
    let cursor_elements = pointer_element.render_elements::<PointerRenderElement<GlesRenderer>>(
        backend.renderer(),
        cursor_pos_scaled,
        scale,
        1.0, // alpha
    );

    {
        let (renderer, mut framebuffer) = backend.bind().unwrap();

        render_output::<_, PointerRenderElement<GlesRenderer>, _, _>(  // Change type parameter
            output,
            renderer,
            &mut framebuffer,
            1.0, // alpha
            age, // buffer age for damage tracking
            [space],
            cursor_elements.as_slice(),  // Pass cursor elements here
            damage_tracker,
            [0.1, 0.1, 0.1, 1.0], // clear color (dark gray)
        )
        .unwrap();
        // framebuffer and renderer are dropped here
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

### For Udev Backend

The udev backend renders directly to DRM surfaces. Update `src/udev.rs` - `render_drm_surface()` function:

**Important:** For the udev backend, cursor elements must be added **FIRST** to the render list (the renderer processes elements in reverse order, so cursor will render on top):

```rust
fn render_drm_surface(
    state: &mut State,
    udev_data: &mut UdevData,
    node: DrmNode,
    crtc: crtc::Handle,
    pointer_element: &mut PointerElement<GlesTexture>,
    start_time: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    // ... get device, surface, output, renderer ...

    // Update pointer element
    pointer_element.set_current_delay(&state.clock);
    pointer_element.set_status(state.cursor_status.clone());
    
    // Calculate cursor position
    let fractional = output.current_scale().fractional_scale();
    let scale = Scale::<f64>::from(fractional);
    let output_geo = state.space.output_geometry(output)?;
    let cursor_pos: Point<f64, Logical> = state.pointer_location - output_geo.loc.to_f64();
    let cursor_pos_physical = cursor_pos.to_physical(scale);
    let cursor_pos_scaled = cursor_pos_physical.to_i32_round();
    
    // Build render elements: cursor FIRST, then windows
    // (renderer processes in reverse order, so cursor renders on top)
    let mut elements: Vec<UdevRenderElement<GlesRenderer>> = Vec::new();
    
    // Add cursor elements FIRST
    let cursor_elements = pointer_element.render_elements::<UdevRenderElement<GlesRenderer>>(
        renderer.as_mut(),
        cursor_pos_scaled,
        scale,
        1.0,
    );
    elements.extend(cursor_elements);
    
    // Add window elements AFTER cursor
    for window in windows_to_render.iter() {
        // ... collect window elements ...
        elements.extend(window_elements);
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
    
    // ... send frame callbacks, refresh space ...
    Ok(())
}
```

**Key differences:**
- **Winit**: Uses `render_output()` helper function
- **Udev**: Uses `surface.compositor.render_frame()` directly
- **Winit**: Cursor elements passed as custom elements parameter
- **Udev**: Cursor elements added FIRST to main elements list
- **Udev**: Must use combined `UdevRenderElement` enum (includes both window and cursor elements)

**What this does:**
- Updates pointer element animation frame based on clock
- Sets cursor status (hidden/default/surface)
- Calculates cursor position in physical coordinates
- Gets cursor render elements
- Passes cursor elements to `render_output()` so cursor is drawn

**Key Changes:**
- Changed render element type from `WaylandSurfaceRenderElement` to `PointerRenderElement`
- Added cursor elements to custom elements parameter
- Cursor is now rendered on top of windows

---

## Step 9: Initialize Pointer Element in Main

### For Winit Backend

Update `src/main.rs`:

Add imports:

```rust
mod input;
mod output;
mod pointer;  // Add this
mod render;
mod setup;
mod states;

use crate::input::handle_winit_events;
use crate::output::update_output_size_if_needed;
use crate::pointer::PointerElement;  // Add this
use crate::render::render_frame;
use crate::setup::setup_tracing;
use crate::states::{ClientData, State, TilingLayout};
```

Add to `Data` struct:

```rust
struct Data {
    display: Display<State>,
    state: State,
    backend: smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    winit: smithay::backend::winit::WinitEventLoop,
    output: Output,
    damage_tracker: OutputDamageTracker,
    start_time: Instant,
    seat: Seat<State>,
    pointer_element: PointerElement<smithay::backend::renderer::gles::GlesTexture>,  // Add this
}
```

Initialize pointer element:

```rust
    // Create damage tracker
    let damage_tracker = OutputDamageTracker::from_output(&output);
    let start_time = Instant::now();

    // Initialize pointer element (backend must be mutable)
    // Note: Make sure backend is declared as `mut` earlier: `let (mut backend, winit_loop) = ...`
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
        pointer_element,  // Add this
    };
```

Update render call:

```rust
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
            &mut data.pointer_element,  // Add this
            &data.state.clock,  // Add this
            data.state.cursor_status.clone(),  // Add this
            data.state.pointer_location,  // Add this
        );

        data.state.space.refresh();
        data.display.flush_clients().unwrap();

        TimeoutAction::ToDuration(Duration::from_millis(16)) // ~60 FPS
    })?;
```

### For Udev Backend

Update `src/udev.rs` - `init_udev()` function:

The pointer element is initialized after the GPU manager is set up:

```rust
pub fn init_udev() -> Result<(), Box<dyn std::error::Error>> {
    // ... initialization code ...
    
    // Initialize pointer element (after GPU manager is ready)
    let mut renderer_for_pointer = udev_data
        .gpus
        .single_renderer(&udev_data.primary_gpu)
        .map_err(|e| format!("Failed to get renderer for pointer: {:?}", e))?;
    let pointer_element = PointerElement::new(renderer_for_pointer.as_mut());
    
    // Add to calloop data
    let mut calloopdata = UdevCalloopData {
        display,
        state,
        udev_data,
        display_handle,
        libinput_context,
        start_time,
        pointer_element,  // Add this
        seat,
    };
    
    // ... rest of initialization ...
}
```

The pointer element is automatically used in `render_drm_surface()` which is called by the render timer.

**What this does:**
- Creates pointer element after backend is initialized
- Adds it to `Data` struct
- Passes all necessary parameters to `render_frame()`

---

## Testing

### Build and Run

```bash
cargo run
```

### What to Test

1. **Cursor Visibility**: You should see a cursor on screen
2. **Cursor Movement**: Move mouse - cursor should follow
3. **Window Focus**: Click on a window - it should come to front and receive focus
4. **Click Outside**: Click on empty space - all windows should lose focus
5. **Animated Cursor**: If using animated cursor theme, cursor should animate

### Test with a Client

In another terminal:

```bash
WAYLAND_DISPLAY=wayland-0 alacritty
```

Then:
- Move mouse over the terminal window
- Click to focus it
- Cursor should be visible and follow mouse movement

---

## Summary

You've successfully added pointer support! Your compositor now has:

- ✅ Cursor rendering (X11 theme or custom surface)
- ✅ Pointer motion tracking
- ✅ Window focus on click
- ✅ Surface under pointer detection
- ✅ Client cursor support

**Key Files Modified:**
- `Cargo.toml`: Added `xcursor` dependency
- `src/pointer.rs`: New file for cursor rendering
- `src/states.rs`: Added clock, cursor_status, pointer_location
- `src/input.rs`: Added motion and button event handling (both winit and libinput)
- `src/render.rs`: Updated to render cursor (winit backend)
- `src/udev.rs`: Updated to render cursor (udev backend)
- `src/main.rs`: Initialize pointer element and pass to render

**Backend-Specific Notes:**

**Winit Backend:**
- Uses `handle_winit_events()` function
- Only receives `PointerMotionAbsolute` events
- Uses `render_output()` helper for rendering
- Cursor elements passed as custom elements parameter

**Udev Backend:**
- Uses `handle_libinput_events()` function
- Receives both `PointerMotion` (relative) and `PointerMotionAbsolute` events
- Uses `surface.compositor.render_frame()` directly
- Cursor elements must be added FIRST to render list (renders on top)
- Requires combined `UdevRenderElement` enum

**Next Steps:**
- Window dragging (move windows with mouse)
- Window resizing (resize windows with mouse)
- Pointer constraints (confine cursor to window)
- Touch input support

For more information on the udev backend, see [UDEV_GUIDE.md](UDEV_GUIDE.md).

Happy compositing! 🖱️

