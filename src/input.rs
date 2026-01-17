use smithay::{
    backend::{
        input::{
            self, AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event,
            InputEvent, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
            PointerMotionEvent,
        },
        libinput::LibinputInputBackend,
        winit::WinitEvent,
    },
    desktop::WindowSurfaceType,
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{AxisFrame, ButtonEvent, MotionEvent, RelativeMotionEvent},
        Seat,
    },
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::states::{State, TilingLayout};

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
                    |_state, modifiers, handle| {
                        let sym = handle.modified_sym();

                        // Only intercept on key press, not release, and when shift is held
                        // modifiers is &ModifiersState with fields: ctrl, alt, shift, caps_lock, logo, num_lock,
                        // iso_level3_shift, iso_level5_shift, serialized
                        // Note: modifiers reflect the state BEFORE this key event, so we need to check
                        // if shift is already held OR if the current key being pressed IS shift
                        // Check modifiers - these reflect state BEFORE this key event
                        let super_held = modifiers.logo;
                        let shift_held = modifiers.shift;
                        let alt_held = modifiers.alt;
                        
                        // Check for Alt+Escape to exit compositor
                        if press_state == KeyState::Pressed && alt_held && sym == keysyms::KEY_Escape.into() {
                            return FilterResult::Intercept(2); // Quit compositor
                        }
                        
                        if press_state == KeyState::Pressed && shift_held {
                            if sym == keysyms::KEY_t.into() || sym == keysyms::KEY_T.into() {
                                FilterResult::Intercept(1) // Launch alacritty
                            } else if sym == keysyms::KEY_Q.into() {
                                FilterResult::Intercept(2) // Quit compositor
                            } else if sym == keysyms::KEY_W.into() {
                                FilterResult::Intercept(3) // Launch localsend
                            } else if sym == keysyms::KEY_M.into() {
                                FilterResult::Intercept(4) // Switch to master-stack
                            } else if sym == keysyms::KEY_V.into() {
                                FilterResult::Intercept(5) // Switch to vertical
                            } else if sym == keysyms::KEY_space.into() {
                                FilterResult::Intercept(6) // Toggle floating/tiled
                            } else {
                                FilterResult::Forward
                            }
                        } else {
                            FilterResult::Forward
                        }
                    },
                );

                // Only handle actions on key press, not release
                // Note: We can also check modifiers here after processing, but the filter closure
                // should have already checked them. If shift detection isn't working, we might need
                // to check the keyboard's current modifiers state here instead.
                if press_state == KeyState::Pressed {
                    // Alternative: Check modifiers from keyboard handle after processing
                    // let keyboard_modifiers = seat.get_keyboard().unwrap().modifiers();
                    // if keyboard_modifiers.shift { ... }
                    
                    match action {
                        Some(1) => {
                            let _ = std::process::Command::new("alacritty").spawn();
                        }
                        Some(2) => {
                            std::process::exit(0);
                        }
                        Some(3) => {
                            let _ = std::process::Command::new("micro").spawn();
                        }
                        Some(4) => {
                            state.set_tiling_layout(TilingLayout::MasterStack);
                        }
                        Some(5) => {
                            state.set_tiling_layout(TilingLayout::Vertical);
                        }
                        Some(6) => {
                            state.toggle_floating_mode();
                        }
                        _ => {}
                    }
                }
            }

            // Handle pointer motion events
            if let InputEvent::PointerMotionAbsolute { ref event, .. } = event {
                // Get output and its geometry
                let output = state.space.outputs().next().unwrap();
                let output_geo = state.space.output_geometry(&output).unwrap();
                
                // Transform absolute position to logical coordinates
                let pointer_location = event.position_transformed(output_geo.size);
                
                // Update pointer location in state
                state.pointer_location = pointer_location;

                // Update floating window grab if active (only moves window if grab is active)
                // We still forward motion events to client even during grab
                if state.floating.is_grabbing() {
                    if state.floating.update_grab(pointer_location) {
                        if let Some(grabbed_window) = state.floating.grabbed_window() {
                            state.floating.apply_geometry(grabbed_window, &mut state.space);
                        }
                    }
                }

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

            // Handle pointer button events
            if let InputEvent::PointerButton { event, .. } = event {
                let pointer = seat.get_pointer().unwrap();
                let keyboard = seat.get_keyboard().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                let button = event.button_code();
                let button_state = event.state();

                // FIRST: Calculate surface under pointer and ensure pointer knows it
                // This is critical - pointer must know which surface to send events to
                let surface_under = state
                    .space
                    .element_under(pointer.current_location())
                    .and_then(|(window, location)| {
                        window
                            .surface_under(
                                pointer.current_location() - location.to_f64(),
                                WindowSurfaceType::ALL,
                            )
                            .map(|(s, p)| (s, (p + location).to_f64()))
                    });

                // Update pointer's knowledge of surface under it (like MagmaWM does in motion)
                // This ensures button events go to the correct surface
                pointer.motion(
                    state,
                    surface_under.clone(),
                    &MotionEvent {
                        location: pointer.current_location(),
                        serial,
                        time: event.time_msec(),
                    },
                );

                // SECOND: Set focus based on what's under pointer (like MagmaWM)
                // This ensures the client knows it has focus before receiving button events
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

                // THIRD: Handle window dragging (only if button pressed and in title bar)
                if ButtonState::Pressed == button_state {
                    if let Some((window, _loc)) = state
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        // Check for floating window drag/resize (only for left mouse button)
                        if button == 272 { // Left mouse button
                            if let Some(window_geo) = state.space.element_geometry(&window) {
                                let cursor_pos = pointer.current_location();
                                
                                // Check if cursor is in title bar (for movement) or on edge (for resize)
                                let is_in_title_bar = state.floating.is_in_title_bar(cursor_pos, window_geo);
                                let resize_edges = state.floating.get_resize_edges(
                                    &window,
                                    cursor_pos,
                                    window_geo,
                                );

                                // Only start grab if in title bar or on resize edge
                                // Otherwise, let the client handle the event (for text selection, etc.)
                                if is_in_title_bar || !resize_edges.is_none() {
                                    state.floating.start_grab(
                                        window.clone(),
                                        cursor_pos,
                                        window_geo,
                                        resize_edges,
                                    );
                                }
                            }
                        }
                    }
                } else {
                    // Button released - end grab
                    if let Some(grabbed_window) = state.floating.end_grab() {
                        // Apply final geometry
                        state.floating.apply_geometry(&grabbed_window, &mut state.space);
                    }
                }

                // FOURTH: ALWAYS forward button event to client (like MagmaWM)
                // This must happen AFTER setting focus and ensuring pointer knows the surface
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
        }
    });
}

pub fn handle_libinput_events(
    state: &mut State,
    seat: &Seat<State>,
    event: InputEvent<LibinputInputBackend>,
) {
    match event {
        InputEvent::Keyboard { event, .. } => {
            let serial = SERIAL_COUNTER.next_serial();
            let time = Event::time_msec(&event);
            let press_state = event.state();

            let action = seat.get_keyboard().unwrap().input::<u8, _>(
                state,
                event.key_code(),
                press_state,
                serial,
                time,
                |_state, modifiers, handle| {
                    let sym = handle.modified_sym();
                    let super_held = modifiers.logo;
                    let alt_held = modifiers.alt;
                    let shift_held = modifiers.shift;

                    if press_state == KeyState::Pressed && alt_held && sym == keysyms::KEY_Escape.into() {
                        return FilterResult::Intercept(2); // Quit compositor
                    }

                    if press_state == KeyState::Pressed && shift_held {
                        if sym == keysyms::KEY_t.into() || sym == keysyms::KEY_T.into() {
                            FilterResult::Intercept(1) // Launch alacritty
                        } else if sym == keysyms::KEY_Q.into() {
                            FilterResult::Intercept(2) // Quit compositor
                        } else if sym == keysyms::KEY_W.into() {
                            FilterResult::Intercept(3) // Launch localsend
                        } else if sym == keysyms::KEY_M.into() {
                            FilterResult::Intercept(4) // Switch to master-stack
                        } else if sym == keysyms::KEY_V.into() {
                            FilterResult::Intercept(5) // Switch to vertical
                        } else if sym == keysyms::KEY_space.into() {
                            FilterResult::Intercept(6) // Toggle floating/tiled
                        } else {
                            FilterResult::Forward
                        }
                    } else {
                        FilterResult::Forward
                    }
                },
            );

            if press_state == KeyState::Pressed {
                match action {
                    Some(1) => {
                        tracing::info!("[KEY] Super+T pressed - launching alacritty");
                        match std::process::Command::new("alacritty").spawn() {
                            Ok(_) => tracing::info!("[KEY] alacritty launched successfully"),
                            Err(e) => tracing::error!("[KEY] Failed to launch alacritty: {:?}", e),
                        }
                    }
                    Some(2) => {
                        tracing::info!("[KEY] Alt+Esc pressed - exiting compositor");
                        std::process::exit(0);
                    }
                    Some(3) => {
                        tracing::info!("[KEY] Super+W pressed - launching localsend");
                        match std::process::Command::new("localsend").spawn() {
                            Ok(_) => tracing::info!("[KEY] localsend launched successfully"),
                            Err(e) => tracing::error!("[KEY] Failed to launch localsend: {:?}", e),
                        }
                    }
                    Some(4) => {
                        tracing::info!("[KEY] Super+M pressed - switching to master-stack layout");
                        state.set_tiling_layout(TilingLayout::MasterStack);
                    }
                    Some(5) => {
                        tracing::info!("[KEY] Super+V pressed - switching to vertical layout");
                        state.set_tiling_layout(TilingLayout::Vertical);
                    }
                    Some(6) => {
                        tracing::info!("[KEY] Super+Space pressed - toggling floating/tiled mode");
                        state.toggle_floating_mode();
                    }
                    _ => {}
                }
            }
        }
        InputEvent::PointerMotion { event } => {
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

            // Update floating window grab if active (only moves window if grab is active)
            // We still forward motion events to client even during grab
            if state.floating.is_grabbing() {
                if state.floating.update_grab(state.pointer_location) {
                    if let Some(grabbed_window) = state.floating.grabbed_window() {
                        state.floating.apply_geometry(grabbed_window, &mut state.space);
                    }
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

            // Update floating window grab if active (only moves window if grab is active)
            // We still forward motion events to client even during grab
            if state.floating.is_grabbing() {
                if state.floating.update_grab(state.pointer_location) {
                    if let Some(grabbed_window) = state.floating.grabbed_window() {
                        state.floating.apply_geometry(grabbed_window, &mut state.space);
                    }
                }
            }

            let pointer = seat.get_pointer().unwrap();

            // Find surface under pointer - ALWAYS calculate this for forwarding to client
            // This allows text selection even when not dragging
            // Match MagmaWM's pattern: calculate surface_under before forwarding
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
        InputEvent::PointerButton { event, .. } => {
            let pointer = seat.get_pointer().unwrap();
            let keyboard = seat.get_keyboard().unwrap();
            let serial = SERIAL_COUNTER.next_serial();
            let button = event.button_code();
            let button_state = event.state();

            // FIRST: Calculate surface under pointer and ensure pointer knows it
            // This is critical - pointer must know which surface to send events to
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

            // Update pointer's knowledge of surface under it (like MagmaWM does in motion)
            // This ensures button events go to the correct surface
            pointer.motion(
                state,
                surface_under.clone(),
                &MotionEvent {
                    location: state.pointer_location,
                    serial,
                    time: event.time_msec(),
                },
            );

            // SECOND: Set focus based on what's under pointer (like MagmaWM)
            // This ensures the client knows it has focus before receiving button events
            if let Some((window, _loc)) = state
                .space
                .element_under(state.pointer_location)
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

            // THIRD: Handle window dragging (only if button pressed and in title bar)
            if ButtonState::Pressed == button_state {
                if let Some((window, _loc)) = state
                    .space
                    .element_under(state.pointer_location)
                    .map(|(w, l)| (w.clone(), l))
                {
                    // Check for floating window drag/resize (only for left mouse button)
                    if button == 272 { // Left mouse button
                        if let Some(window_geo) = state.space.element_geometry(&window) {
                            // Check if cursor is in title bar (for movement) or on edge (for resize)
                            let is_in_title_bar = state.floating.is_in_title_bar(
                                state.pointer_location,
                                window_geo,
                            );
                            let resize_edges = state.floating.get_resize_edges(
                                &window,
                                state.pointer_location,
                                window_geo,
                            );

                            // Only start grab if in title bar or on resize edge
                            // Otherwise, let the client handle the event (for text selection, etc.)
                            if is_in_title_bar || !resize_edges.is_none() {
                                state.floating.start_grab(
                                    window.clone(),
                                    state.pointer_location,
                                    window_geo,
                                    resize_edges,
                                );
                            }
                        }
                    }
                }
            } else {
                // Button released - end grab
                if let Some(grabbed_window) = state.floating.end_grab() {
                    // Apply final geometry
                    state.floating.apply_geometry(&grabbed_window, &mut state.space);
                }
            }

            // FOURTH: ALWAYS forward button event to client (like MagmaWM)
            // This must happen AFTER setting focus and ensuring pointer knows the surface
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
        InputEvent::PointerAxis { event, .. } => {
            let horizontal_amount: f64 = event.amount(input::Axis::Horizontal).unwrap_or_else(|| {
                event.amount_v120(input::Axis::Horizontal).unwrap_or(0.0) * 3.0
            });
            let vertical_amount: f64 = event.amount(input::Axis::Vertical).unwrap_or_else(|| {
                event.amount_v120(input::Axis::Vertical).unwrap_or(0.0) * 3.0
            });
            let horizontal_amount_discrete: Option<f64> = event.amount_v120(input::Axis::Horizontal);
            let vertical_amount_discrete: Option<f64> = event.amount_v120(input::Axis::Vertical);

            let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
            if horizontal_amount != 0.0 {
                frame = frame.value(Axis::Horizontal, horizontal_amount);
                if let Some(discrete) = horizontal_amount_discrete {
                    frame = frame.v120(Axis::Horizontal, discrete as i32);
                }
            } else if event.source() == AxisSource::Finger {
                frame = frame.stop(Axis::Horizontal);
            }
            if vertical_amount != 0.0 {
                frame = frame.value(Axis::Vertical, vertical_amount);
                if let Some(discrete) = vertical_amount_discrete {
                    frame = frame.v120(Axis::Vertical, discrete as i32);
                }
            } else if event.source() == AxisSource::Finger {
                frame = frame.stop(Axis::Vertical);
            }
            if let Some(ptr) = seat.get_pointer() {
                ptr.axis(state, frame);
            }
        }
        InputEvent::DeviceAdded { mut device } => {
            // Configure touchpad settings
            device.config_tap_set_enabled(true).ok();
            device.config_tap_set_drag_enabled(true).ok();
        }
        _ => {}
    }
}

