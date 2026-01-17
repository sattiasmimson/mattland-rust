// Floating window management - allows windows to be moved and resized freely

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle},
};
use std::collections::HashMap;

/// Resize edge flags (bitmask)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResizeEdges(u32);

impl ResizeEdges {
    pub const NONE: ResizeEdges = ResizeEdges(0);
    pub const TOP: ResizeEdges = ResizeEdges(1);
    pub const BOTTOM: ResizeEdges = ResizeEdges(2);
    pub const LEFT: ResizeEdges = ResizeEdges(4);
    pub const RIGHT: ResizeEdges = ResizeEdges(8);

    pub fn contains(&self, other: ResizeEdges) -> bool {
        (self.0 & other.0) != 0
    }

    pub fn is_none(&self) -> bool {
        self.0 == 0
    }
}

impl std::ops::BitOr for ResizeEdges {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        ResizeEdges(self.0 | rhs.0)
    }
}

impl std::ops::BitAnd for ResizeEdges {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        ResizeEdges(self.0 & rhs.0)
    }
}

/// Window geometry for floating windows
#[derive(Debug, Clone)]
pub struct FloatingGeometry {
    pub x: f64,
    pub y: f64,
    pub width: i32,
    pub height: i32,
}

impl Default for FloatingGeometry {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 800,
            height: 600,
        }
    }
}

/// State for window dragging/resizing
#[derive(Debug, Clone)]
pub struct GrabState {
    pub window: Window,
    pub grab_x: f64,  // Relative x position within window
    pub grab_y: f64,  // Relative y position within window
    pub initial_geometry: FloatingGeometry,
    pub resize_edges: ResizeEdges,
}

/// Floating window manager
pub struct FloatingManager {
    /// Window positions and sizes (in logical coordinates)
    geometries: HashMap<Window, FloatingGeometry>,
    /// Currently grabbed window (being moved or resized)
    grab_state: Option<GrabState>,
    /// Edge detection threshold in pixels
    edge_threshold: f64,
    /// Minimum window size
    min_width: i32,
    min_height: i32,
    /// Title bar height (only this area allows window movement)
    title_bar_height: f64,
}

impl FloatingManager {
    pub fn new() -> Self {
        Self {
            geometries: HashMap::new(),
            grab_state: None,
            edge_threshold: 8.0,
            min_width: 100,
            min_height: 100,
            title_bar_height: 30.0,
        }
    }

    /// Check if cursor is in the title bar area (allows movement)
    pub fn is_in_title_bar(
        &self,
        cursor_pos: Point<f64, Logical>,
        window_geo: Rectangle<i32, Logical>,
    ) -> bool {
        let (cx, cy): (f64, f64) = cursor_pos.into();
        let (wx, wy) = (window_geo.loc.x as f64, window_geo.loc.y as f64);
        let ww = window_geo.size.w as f64;

        let rel_x = cx - wx;
        let rel_y = cy - wy;

        // Check if cursor is in the title bar area (top of window)
        rel_y >= 0.0 && rel_y < self.title_bar_height && rel_x >= 0.0 && rel_x <= ww
    }

    /// Get or create geometry for a window
    pub fn get_or_create_geometry(&mut self, window: &Window) -> &mut FloatingGeometry {
        self.geometries
            .entry(window.clone())
            .or_insert_with(|| FloatingGeometry::default())
    }

    /// Get geometry for a window (if it exists)
    pub fn get_geometry(&self, window: &Window) -> Option<&FloatingGeometry> {
        self.geometries.get(window)
    }

    /// Remove geometry for a window
    pub fn remove_window(&mut self, window: &Window) {
        self.geometries.remove(window);
        if let Some(ref grab) = self.grab_state {
            if grab.window == *window {
                self.grab_state = None;
            }
        }
    }

    /// Check if cursor is near a window edge
    pub fn get_resize_edges(
        &self,
        _window: &Window,
        cursor_pos: Point<f64, Logical>,
        window_geo: Rectangle<i32, Logical>,
    ) -> ResizeEdges {
        let threshold = self.edge_threshold;
        let (cx, cy): (f64, f64) = cursor_pos.into();
        let (wx, wy) = (window_geo.loc.x as f64, window_geo.loc.y as f64);
        let (ww, wh) = (window_geo.size.w as f64, window_geo.size.h as f64);

        let rel_x = cx - wx;
        let rel_y = cy - wy;

        let mut edges = ResizeEdges::NONE;

        // Check horizontal edges
        if rel_x >= 0.0 && rel_x < threshold && rel_y >= -threshold && rel_y <= wh + threshold {
            edges = edges | ResizeEdges::LEFT;
        }
        if rel_x > ww - threshold
            && rel_x <= ww
            && rel_y >= -threshold
            && rel_y <= wh + threshold
        {
            edges = edges | ResizeEdges::RIGHT;
        }

        // Check vertical edges
        if rel_y < 0.0 && rel_y >= -threshold && rel_x >= 0.0 && rel_x <= ww {
            edges = edges | ResizeEdges::TOP;
        }
        if rel_y >= wh - threshold && rel_y <= wh + threshold && rel_x >= 0.0 && rel_x <= ww {
            edges = edges | ResizeEdges::BOTTOM;
        }

        edges
    }

    /// Start grabbing a window (for moving or resizing)
    pub fn start_grab(
        &mut self,
        window: Window,
        cursor_pos: Point<f64, Logical>,
        window_geo: Rectangle<i32, Logical>,
        resize_edges: ResizeEdges,
    ) {
        let _geometry = self.get_or_create_geometry(&window).clone();
        let (cx, cy): (f64, f64) = cursor_pos.into();
        let (wx, wy) = (window_geo.loc.x as f64, window_geo.loc.y as f64);

        let grab_x = if resize_edges.is_none() {
            // Moving: grab position relative to window
            cx - wx
        } else {
            // Resizing: absolute cursor position
            cx
        };

        let grab_y = if resize_edges.is_none() {
            // Moving: grab position relative to window
            cy - wy
        } else {
            // Resizing: absolute cursor position
            cy
        };

        self.grab_state = Some(GrabState {
            window: window.clone(),
            grab_x,
            grab_y,
            initial_geometry: FloatingGeometry {
                x: wx,
                y: wy,
                width: window_geo.size.w,
                height: window_geo.size.h,
            },
            resize_edges,
        });
    }

    /// Update window position/size during grab
    pub fn update_grab(&mut self, cursor_pos: Point<f64, Logical>) -> bool {
        let grab = match &mut self.grab_state {
            Some(g) => g,
            None => return false,
        };

        let (cx, cy): (f64, f64) = cursor_pos.into();
        let mut new_geo = grab.initial_geometry.clone();

        if grab.resize_edges.is_none() {
            // Moving window
            new_geo.x = cx - grab.grab_x;
            new_geo.y = cy - grab.grab_y;
        } else {
            // Resizing window
            let dx = cx - grab.grab_x;
            let dy = cy - grab.grab_y;

            if grab.resize_edges.contains(ResizeEdges::LEFT) {
                let width_change = -dx;
                new_geo.width = (grab.initial_geometry.width as f64 + width_change) as i32;
                new_geo.x = (grab.initial_geometry.x + dx) as f64;
            } else if grab.resize_edges.contains(ResizeEdges::RIGHT) {
                new_geo.width = (grab.initial_geometry.width as f64 + dx) as i32;
            }

            if grab.resize_edges.contains(ResizeEdges::TOP) {
                let height_change = -dy;
                new_geo.height = (grab.initial_geometry.height as f64 + height_change) as i32;
                new_geo.y = (grab.initial_geometry.y + dy) as f64;
            } else if grab.resize_edges.contains(ResizeEdges::BOTTOM) {
                new_geo.height = (grab.initial_geometry.height as f64 + dy) as i32;
            }

            // Apply minimum size constraints
            if new_geo.width < self.min_width {
                if grab.resize_edges.contains(ResizeEdges::LEFT) {
                    new_geo.x = (grab.initial_geometry.x
                        + (grab.initial_geometry.width - self.min_width) as f64)
                        as f64;
                }
                new_geo.width = self.min_width;
            }

            if new_geo.height < self.min_height {
                if grab.resize_edges.contains(ResizeEdges::TOP) {
                    new_geo.y = (grab.initial_geometry.y
                        + (grab.initial_geometry.height - self.min_height) as f64)
                        as f64;
                }
                new_geo.height = self.min_height;
            }
        }

        // Update geometry
        if let Some(geo) = self.geometries.get_mut(&grab.window) {
            *geo = new_geo;
            true
        } else {
            false
        }
    }

    /// End grab (release window)
    pub fn end_grab(&mut self) -> Option<Window> {
        let window = self.grab_state.as_ref().map(|g| g.window.clone());
        self.grab_state = None;
        window
    }

    /// Check if a window is currently being grabbed
    pub fn is_grabbing(&self) -> bool {
        self.grab_state.is_some()
    }

    /// Get the currently grabbed window
    pub fn grabbed_window(&self) -> Option<&Window> {
        self.grab_state.as_ref().map(|g| &g.window)
    }

    /// Get resize edges for currently grabbed window
    pub fn current_resize_edges(&self) -> ResizeEdges {
        self.grab_state
            .as_ref()
            .map(|g| g.resize_edges)
            .unwrap_or(ResizeEdges::NONE)
    }

    /// Apply floating geometry to a window in the space
    pub fn apply_geometry(&self, window: &Window, space: &mut smithay::desktop::Space<Window>) {
        if let Some(geo) = self.geometries.get(window) {
            let pos = (geo.x as i32, geo.y as i32);
            space.map_element(window.clone(), pos, false);

            // Update window size via toplevel configure
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some((geo.width, geo.height).into());
                });
                toplevel.send_pending_configure();
            }
        }
    }

    /// Initialize geometry for a new window (centered on output)
    pub fn initialize_window_geometry(
        &mut self,
        window: &Window,
        output_width: i32,
        output_height: i32,
    ) {
        let default_width = 800.min(output_width - 100);
        let default_height = 600.min(output_height - 100);
        let x = ((output_width - default_width) / 2) as f64;
        let y = ((output_height - default_height) / 2) as f64;

        self.geometries.insert(
            window.clone(),
            FloatingGeometry {
                x,
                y,
                width: default_width,
                height: default_height,
            },
        );
    }
}

impl Default for FloatingManager {
    fn default() -> Self {
        Self::new()
    }
}

