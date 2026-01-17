use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_shell,
    desktop::{Space, Window},
    input::{pointer::CursorImageStatus, Seat, SeatHandler, SeatState},
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend,
            protocol::{wl_buffer, wl_output::WlOutput, wl_seat, wl_surface::WlSurface},
            Client,
        },
    },
    utils::{Clock, Logical, Monotonic, Point, Serial},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            with_states, CompositorClientState, CompositorHandler, CompositorState,
            SurfaceAttributes,
        },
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

use crate::floating::FloatingManager;

/// Window tiling layout mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingLayout {
    /// Master-stack: First window on left (master), rest stacked on right
    MasterStack,
    /// Vertical: All windows stacked vertically, equal width
    Vertical,
}

pub struct State {
    pub clock: Clock<Monotonic>,
    pub compositor_state: CompositorState,
    pub data_device_state: DataDeviceState,
    pub seat_state: SeatState<Self>,
    pub shm_state: ShmState,
    pub space: Space<Window>,
    pub output_manager_state: OutputManagerState,
    pub xdg_shell_state: XdgShellState,
    pub tiling_layout: TilingLayout,
    pub cursor_status: CursorImageStatus,
    pub pointer_location: Point<f64, Logical>,
    pub floating: FloatingManager,
}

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
        // Check buffer state BEFORE on_commit_buffer_handler (which consumes the buffer)
        let (app_id, title, has_buffer) = with_states(surface, |states| {
            let app_id = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().app_id.clone());
            let title = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().title.clone());
            
            // Check if surface has a buffer (check pending state before commit handler consumes it)
            let mut cached_state = states.cached_state.get::<SurfaceAttributes>();
            let has_buffer = cached_state.pending().buffer.is_some() || cached_state.current().buffer.is_some();
            
            (app_id, title, has_buffer)
        });
        
        on_commit_buffer_handler::<Self>(surface);

        if let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false))
            .cloned()
        {
            use smithay::utils::IsAlive;
            
            let app_id_str = app_id.as_deref().unwrap_or("unknown");
            let title_str = title.as_deref().unwrap_or("unknown");
            
            if !has_buffer {
                tracing::warn!(
                    "[COMMIT] Surface commit with NO BUFFER - app_id: '{}', title: '{}', alive: {}",
                    app_id_str,
                    title_str,
                    window.alive()
                );
            } else {
                tracing::debug!(
                    "[COMMIT] Surface commit - app_id: '{}', title: '{}', alive: {}, has_buffer: true",
                    app_id_str,
                    title_str,
                    window.alive()
                );
            }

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
                    tracing::debug!("[COMMIT] Sending initial configure");
                    toplevel.send_pending_configure();
                }
            } else {
                // Log geometry on each commit for debugging
                if let Some(geo) = self.space.element_geometry(&window) {
                    tracing::debug!("[COMMIT] Window geometry: {:?}", geo);
                }
            }
            } else {
                // This might be a popup or other non-toplevel surface - check if it's a popup
                let is_popup = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgPopupSurfaceData>()
                        .is_some()
                });
                
                if is_popup {
                    tracing::debug!("[COMMIT] Popup surface commit (not a toplevel window)");
                } else {
                    // Could be a subsurface, cursor surface, or other non-window surface
                    tracing::debug!("[COMMIT] Surface commit but no matching window found (likely popup, subsurface, or cursor surface)");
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

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        // Update cursor status when client requests cursor change
        self.cursor_status = image;
    }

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
        // Try to get app_id and title from the surface state
        let (app_id, title) = with_states(surface.wl_surface(), |states| {
            let app_id = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().app_id.clone());
            let title = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().title.clone());
            (app_id, title)
        });
        
        let app_id_str = app_id.as_deref().unwrap_or("unknown");
        let title_str = title.as_deref().unwrap_or("unknown");
        
        tracing::info!(
            "[WINDOW] New toplevel window created - app_id: '{}', title: '{}'",
            app_id_str,
            title_str
        );
        
        let window = Window::new_wayland_window(surface.clone());
        use smithay::utils::IsAlive;
        tracing::info!(
            "[WINDOW] Window created, alive before mapping: {}",
            window.alive()
        );
        
        // Send initial configure event immediately after window creation
        // This is critical for clients like chromium that need to know window size before rendering
        if let Some(toplevel) = window.toplevel() {
            tracing::debug!("[WINDOW] Sending initial configure event");
            toplevel.send_pending_configure();
        }
        
        // Initialize floating geometry for the new window
        let output_geometry = self.space.outputs().next().and_then(|output| {
            self.space.output_geometry(output)
        });
        
        if let Some(output_geo) = output_geometry {
            let output_width = output_geo.size.w;
            let output_height = output_geo.size.h;
            tracing::debug!(
                "[WINDOW] Initializing floating geometry, output: {}x{}",
                output_width,
                output_height
            );
            self.floating.initialize_window_geometry(&window, output_width, output_height);
            
            // Apply floating geometry
            self.floating.apply_geometry(&window, &mut self.space);
            
            if let Some(geo) = self.space.element_geometry(&window) {
                tracing::info!("[WINDOW] Window mapped, geometry: {:?}", geo);
            }
        } else {
            tracing::warn!("[WINDOW] No output geometry, mapping at (0,0)");
            self.space.map_element(window.clone(), (0, 0), false);
        }
        
        tracing::info!(
            "[WINDOW] Window alive after mapping: {}",
            window.alive()
        );
        
        let window_count = self.space.elements().count();
        let alive_count = self.space.elements().filter(|w| w.alive()).count();
        tracing::debug!(
            "[WINDOW] Total windows in space: {} ({} alive)",
            window_count,
            alive_count
        );
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        // Get app_id and title before window is destroyed
        let (app_id, title) = with_states(surface.wl_surface(), |states| {
            let app_id = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().app_id.clone());
            let title = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().title.clone());
            (app_id, title)
        });
        
        let app_id_str = app_id.as_deref().unwrap_or("unknown");
        let title_str = title.as_deref().unwrap_or("unknown");
        
        tracing::warn!(
            "[WINDOW] Window destroyed - app_id: '{}', title: '{}'",
            app_id_str,
            title_str
        );
        
        // Find and remove the window from floating manager
        if let Some(window) = self.space.elements().find(|w| {
            w.toplevel().map(|t| t.wl_surface() == surface.wl_surface()).unwrap_or(false)
        }) {
            self.floating.remove_window(&window);
            tracing::info!("[WINDOW] Window removed from floating manager");
        } else {
            tracing::warn!("[WINDOW] Window destroyed but not found in space");
        }
    }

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

impl State {
    /// Refresh window geometry using the current tiling layout.
    pub fn refresh_geometry(&mut self) {
        let space = &mut self.space;

        // Remove dead elements from space before recalculating geometry
        // This ensures destroyed windows are removed before we try to layout them
        space.refresh();

        // Get the first output available
        let output = match space.outputs().next().cloned() {
            Some(output) => output,
            None => {
                tracing::warn!("No output available for tiling");
                return;
            }
        };

        // Get the output's geometry
        let output_geometry = match space.output_geometry(&output) {
            Some(geo) => geo,
            None => {
                tracing::warn!("Could not get output geometry");
                return;
            }
        };
        let output_width = output_geometry.size.w;
        let output_height = output_geometry.size.h;

        // Gap between windows
        let gap = 6;

        // Collect all windows
        let windows: Vec<_> = space.elements().cloned().collect();
        let elements_count = windows.len() as i32;

        if elements_count == 0 {
            return;
        }

        // Store calculated positions and sizes
        let mut resizes = vec![];

        // Calculate layout based on mode
        match self.tiling_layout {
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

        // Apply the calculated positions and sizes
        for (window, dimensions, position) in resizes {
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some(dimensions.into());
                });
                toplevel.send_pending_configure();
            }

            space.map_element(window, position, false);
        }
    }

    /// Calculate master-stack layout
    fn calculate_master_stack_layout(
        windows: &[Window],
        elements_count: i32,
        output_width: i32,
        output_height: i32,
        gap: i32,
        resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
    ) {
        for (i, window) in windows.iter().enumerate() {
            let (mut x, mut y) = (gap, gap);
            let (mut width, mut height) = (output_width - gap * 2, output_height - gap * 2);

            if elements_count > 1 {
                width -= gap;
                width /= 2;
            }

            if i > 0 {
                height /= elements_count - 1;
                x += width + gap;
                y += height * (i as i32 - 1);
            }

            if i > 1 {
                height -= gap;
                y += gap;
            }

            resizes.push((window.clone(), (width, height), (x, y)));
        }
    }

    /// Calculate vertical layout
    fn calculate_vertical_layout(
        windows: &[Window],
        elements_count: i32,
        output_width: i32,
        output_height: i32,
        gap: i32,
        resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
    ) {
        let width = output_width - gap * 2;
        let height_per_window = (output_height - gap * 2) / elements_count;

        for (i, window) in windows.iter().enumerate() {
            let x = gap;
            let mut y = gap + (height_per_window * i as i32);

            if i > 0 {
                y += gap * i as i32;
            }

            let mut height = height_per_window;
            if i == (elements_count - 1) as usize {
                height = output_height - gap - y;
            } else {
                height -= gap;
            }

            resizes.push((window.clone(), (width, height), (x, y)));
        }
    }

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

    /// Toggle between floating and tiled mode for all windows
    pub fn toggle_floating_mode(&mut self) {
        // For now, we just toggle the layout - in the future we could
        // track which windows are floating vs tiled individually
        self.toggle_tiling_layout();
    }
}

#[derive(Default)]
pub struct ClientData {
    pub compositor_state: CompositorClientState,
}

impl backend::ClientData for ClientData {}
