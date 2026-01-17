# Rendering Windows and Surfaces

This guide continues from GUIDE_2.md. Make sure you've completed all steps in GUIDE_1.md and GUIDE_2.md before starting this one.

## Table of Contents

1. [Introduction to Window Rendering](#introduction-to-window-rendering)
2. [Understanding Rendering Backends](#understanding-rendering-backends)
3. [Surface Buffer Handling](#surface-buffer-handling)
4. [Window Tracking and Management](#window-tracking-and-management)
5. [Rendering Surfaces to Screen](#rendering-surfaces-to-screen)
6. [Running Nested vs TTY](#running-nested-vs-tty)
7. [Next Steps](#next-steps)

---

## Introduction to Window Rendering

### What is Window Rendering?

**Rendering** is the process of taking pixel data from clients and displaying it on screen. In a Wayland compositor:

1. **Client creates surface** → You track it
2. **Client attaches buffer** → You receive pixel data
3. **Client commits** → You render the buffer to screen
4. **Repeat** → Window updates appear on screen

**Without rendering:**
- Windows exist but are invisible
- Clients can't see their content
- No visual feedback
- Useless compositor

**With rendering:**
- Windows appear on screen
- Clients see their content
- Visual feedback works
- Functional desktop environment!

### The Rendering Pipeline

```
Client → Surface → Buffer → Compositor → Screen
   ↓        ↓        ↓          ↓          ↓
  Draw    Attach   Pixels    Render    Display
```

**Steps:**
1. Client draws pixels into a buffer
2. Client attaches buffer to surface
3. Client commits surface
4. Compositor reads buffer pixels
5. Compositor renders to screen
6. Screen displays the result

### Option A: Using wayland-server Directly

We'll use `wayland-server` directly and handle rendering ourselves. This gives us:
- Full control over rendering
- Understanding of how it works
- Flexibility in choosing rendering backend

**But it's more work** - we need to:
1. Choose a rendering backend (winit for nested, DRM for TTY)
2. Read buffers from surfaces
3. Track window state (position, size, visibility)
4. Render buffers to screen
5. Handle both nested and TTY modes

### Option B: Using Smithay (mwm's Approach)

mwm uses Smithay's rendering system with OpenGL ES:

```rust
// mwm/src/main.rs
use smithay::backend::{
    renderer::gles::GlesRenderer,
    winit::WinitGraphicsBackend,
};
use smithay::desktop::{Space, Window};
use smithay::desktop::space::render_output;
use smithay::output::OutputDamageTracker;

// Initialize backend (works both nested and TTY)
let (mut backend, mut winit) = winit::init::<GlesRenderer>().unwrap();

// Create space for window management
let mut space = Space::<Window>::default();

// Create output damage tracker for efficient redraws
let mut output_damage_tracker = OutputDamageTracker::from_output(&output);

// Render loop (in timer callback)
let mut elements = Vec::<MyRenderElement>::new();

// Add pointer/cursor elements
elements.extend(pointer_element.render_elements::<MyRenderElement>(
    backend.renderer(),
    cursor_pos_scaled,
    scale,
    1.0,
));

// Add window elements from space
elements.extend(
    state.workspaces.render_elements(&state.space, backend.renderer()),
);

let age = backend.buffer_age().unwrap_or(0);

// Render to output with damage tracking
output_damage_tracker
    .render_output(backend.renderer(), age, &elements, [0.1, 0.0, 0.0, 1.0])
    .unwrap();

render_output::<_, MyRenderElement, _, _>(
    &output,
    backend.renderer(),
    1.0,
    age,
    [&state.space],
    elements.as_slice(),
    &mut output_damage_tracker,
    [0.1, 0.0, 0.0, 1.0],
)
.unwrap();

// Submit the back buffer to the display
backend.submit(None).unwrap();

// Send frame callbacks to clients
state.space.elements().for_each(|window| {
    window.send_frame(
        &output,
        start_time.elapsed(),
        Some(Duration::ZERO),
        |_, _| Some(output.clone()),
    );
});
```

**What Smithay provides:**
- Automatic buffer reading from wayland surfaces
- `Space<Window>` for window management and layout
- `render_elements_from_surface_tree()` to render wayland surfaces
- `OutputDamageTracker` for efficient redraws (only damaged areas)
- `render_output()` function that handles all rendering
- Works nested and TTY automatically

**Pros:**
- Very simple - just provide render elements
- Handles all buffer management automatically
- Efficient damage tracking
- Works nested and TTY automatically
- Window management built-in with `Space`

**Cons:**
- Requires Smithay
- Less control over rendering internals
- Currently uses OpenGL ES (GlesRenderer) - wgpu support may vary

**Note:** mwm uses OpenGL ES (`GlesRenderer`), but you can also use wgpu with Smithay's rendering system if you implement the `Renderer` trait, or use wgpu directly for more control (see Alternative 2 below).

---

## Understanding Rendering Backends

### What is a Rendering Backend?

A **rendering backend** is the system that actually draws pixels to the screen. There are two main types:

1. **Nested Backend** - Renders to a window in another compositor
   - Uses winit (creates a window)
   - Works inside another Wayland/X11 session
   - Good for development/testing
   - Easier to debug

2. **Direct Backend** - Renders directly to hardware
   - Uses DRM/KMS (Direct Rendering Manager)
   - Works in TTY (no other compositor)
   - Production mode
   - More complex setup

### Option 1: Nested Backend (winit)

**What it does:**
- Creates a window in your current desktop environment
- Renders your compositor inside that window
- Clients connect to your compositor
- You see your compositor running inside another compositor

**When to use:**
- Development and testing
- Learning how compositors work
- Debugging rendering issues
- Running alongside your main desktop

**Option A: Using wayland-server Directly**

**Dependencies:**
```toml
[dependencies]
winit = "0.31"
softbuffer = "0.4"  # Software rendering
# OR
wgpu = "0.20"       # GPU rendering
```

**Option B: Using Smithay (mwm's Approach)**

**Dependencies:**
```toml
[dependencies]
smithay = "0.7.0"
# Smithay includes winit backend automatically
```

**Smithay Setup:**
```rust
// mwm/src/main.rs
use smithay::backend::{
    renderer::gles::GlesRenderer,
    winit::WinitGraphicsBackend,
};

// Initialize winit backend with OpenGL ES renderer
let (mut backend, mut winit) = winit::init::<GlesRenderer>().unwrap();

// Get window size
let size = backend.window_size().physical_size;

// Create output for wayland clients
let output = output::Output::new("winit".to_string(), physical_properties);
output.create_global::<State>(&display.handle());

// Set output mode
let mode = output::Mode {
    size,
    refresh: 60_000, // 60 fps
};
output.change_current_state(
    Some(mode),
    Some(Transform::Flipped180),
    None,
    Some((0, 0).into()),
);
output.set_preferred(mode);

// Map output to space
state.space.map_output(&output, (0, 0));
```

**Pros:**
- Very easy to set up
- Works immediately
- Easy to debug
- Can use existing desktop tools
- Smithay handles all the complexity

**Cons:**
- Requires another compositor running
- Not "real" compositor experience
- Performance overhead

### Option 2: Direct Backend (DRM/KMS)

**What it does:**
- Takes control of graphics hardware directly
- Renders directly to monitor
- Full screen control
- True compositor mode

**When to use:**
- Production compositor
- Standalone desktop environment
- Maximum performance
- Full control

**Dependencies:**
```toml
[dependencies]
drm = "0.11"
gbm = "0.3"  # Graphics Buffer Manager
```

**Pros:**
- True compositor experience
- Maximum performance
- Full hardware control
- No dependencies on other compositors

**Cons:**
- More complex setup
- Requires root/privileges
- Harder to debug
- Can break your display if wrong

### Option 3: Hybrid Approach

**Start with nested, add TTY later:**
- Use winit for development
- Add DRM support when ready
- Switch between modes at runtime

**This is what we'll do** - start simple with nested, then add TTY support.

---

## Surface Buffer Handling

### What is a Buffer?

A **buffer** is a chunk of memory containing pixel data. When a client draws something, it:
1. Creates a buffer
2. Fills it with pixels
3. Attaches it to a surface
4. Commits the surface

**Buffer types:**
- `wl_shm_buffer` - Shared memory (most common)
- `wl_drm_buffer` - Direct rendering (GPU)
- `wl_linux_dmabuf_buffer` - DMA buffer (modern GPU)

### Option A: Using wayland-server Directly

With `wayland-server`, you manually handle buffer reading and tracking.

### Option B: Using Smithay (mwm's Approach)

With Smithay, buffer handling is automatic! Smithay's `render_elements_from_surface_tree()` automatically:
- Reads buffers from wayland surfaces
- Handles different buffer types (shm, drm, dmabuf)
- Converts pixel formats
- Manages buffer lifecycle

**How mwm does it:**
```rust
// mwm/src/element.rs
use smithay::backend::renderer::element::surface::{
    render_elements_from_surface_tree, WaylandSurfaceRenderElement,
};

// In your render_elements implementation:
impl AsRenderElements<GlesRenderer> for Window {
    type RenderElement = MyRenderElement;
    
    fn render_elements<E>(
        &self,
        renderer: &mut GlesRenderer,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<E>
    where
        E: From<MyRenderElement>,
    {
        // Smithay automatically reads the buffer and creates render elements!
        render_elements_from_surface_tree(
            renderer,
            self.toplevel().wl_surface(), // The wayland surface
            location,
            scale,
            alpha,
        )
        .into_iter()
        .map(E::from)
        .collect()
    }
}
```

**What Smithay handles automatically:**
- ✅ Buffer reading from shared memory
- ✅ Buffer reading from DRM/dmabuf
- ✅ Pixel format conversion
- ✅ Stride handling
- ✅ Buffer lifecycle management
- ✅ Damage tracking

**You just need to:**
- Track windows in `Space<Window>`
- Call `render_elements_from_surface_tree()` with the surface
- Smithay does the rest!

### Step 1: Track Surface State ✅ IMPLEMENTED

We've created a `Window` struct to track surface state (buffer, position, size):

```rust
// src/window.rs
use wayland_server::backend::ObjectId;

#[derive(Debug, Clone)]
pub struct Window {
    pub surface_id: ObjectId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub buffer: Option<ObjectId>, // current buffer
    pub visible: bool,
    pub title: Option<String>, // window title
    pub app_id: Option<String>, // application ID
}

impl Window {
    pub fn new(surface_id: ObjectId) -> Self {
        Self {
            surface_id,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            buffer: None,
            visible: false,
            title: None,
            app_id: None,
        }
    }
}

// implement hash and eq for HashSet
impl std::hash::Hash for Window {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.surface_id.hash(state);
    }
}

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        self.surface_id == other.surface_id
    }
}

impl Eq for Window {}
```

**What we're tracking:**
- `surface_id` - The surface this window represents
- `x, y` - Window position
- `width, height` - Window size
- `buffer` - Current buffer (if any)
- `visible` - Whether window should be rendered
- `title` - Window title (from XDG toplevel)
- `app_id` - Application ID (from XDG toplevel)

### Step 2: Update CompositorState ✅ IMPLEMENTED

We've added window tracking to `CompositorState`:

```rust
// src/main.rs
use std::collections::{HashSet, HashMap};

#[derive(Debug)]
pub struct CompositorState {
    pub surfaces: HashSet<ObjectId>,
    pub windows: HashMap<ObjectId, Window>, // surface_id -> Window
    pub xdg_surfaces: HashMap<ObjectId, ObjectId>, // xdg_surface_id -> wl_surface_id
    pub toplevels: HashMap<ObjectId, ObjectId>, // toplevel_id -> xdg_surface_id
}

impl CompositorState {
    pub fn new() -> Self {
        Self {
            surfaces: HashSet::new(),
            windows: HashMap::new(),
            xdg_surfaces: HashMap::new(),
            toplevels: HashMap::new(),
        }
    }
    
    // helper to get or create window for a surface
    pub fn get_or_create_window(&mut self, surface_id: ObjectId) -> &mut Window {
        let surface_id_clone = surface_id.clone();
        self.windows.entry(surface_id)
            .or_insert_with(|| Window::new(surface_id_clone))
    }
}
```

**What we're tracking:**
- `windows` - All windows indexed by surface ID
- `xdg_surfaces` - Maps XDG surface ID to Wayland surface ID
- `toplevels` - Maps toplevel ID to XDG surface ID
- Helper method for easy window access

### Step 3: Handle Buffer Attach ✅ IMPLEMENTED

When a client attaches a buffer, we:
1. Store the buffer reference
2. Update window position offset
3. Handle buffer detachment (when buffer is None)

```rust
// src/handlers.rs
impl Dispatch<WlSurface, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        resource: &WlSurface,
        request: wl_surface::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        let surface_id = resource.id();
        
        match request {
            wl_surface::Request::Attach { buffer, x, y } => {
                // clone surface_id for logging
                let surface_id_for_log = surface_id.clone();
                
                // get or create window for this surface
                let window = state.get_or_create_window(surface_id);
                
                // store buffer if provided
                if let Some(buffer) = buffer {
                    window.buffer = Some(buffer.id());
                    tracing::info!("Surface {:?} attached buffer at ({}, {})", surface_id_for_log, x, y);
                } else {
                    // buffer is None - client is detaching
                    window.buffer = None;
                    tracing::info!("Surface {:?} detached buffer", surface_id_for_log);
                }
                
                // update position offset
                window.x = x;
                window.y = y;
            }
            // ... other requests
        }
    }
}
```

**What happens:**
- Client attaches buffer → We store buffer ID in window
- Client detaches buffer (None) → We clear buffer reference
- Position offset is updated
- Window is created automatically if it doesn't exist

### Step 4: Handle Surface Commit ✅ IMPLEMENTED

When a client commits, we:
1. Check if window has a buffer
2. Mark window as visible (ready to render) if buffer exists
3. Hide window if no buffer

```rust
// In Dispatch<WlSurface>:
wl_surface::Request::Commit => {
    if let Some(window) = state.windows.get_mut(&surface_id) {
        if window.buffer.is_some() {
            // mark window as visible and ready to render
            window.visible = true;
            tracing::info!("Surface {:?} committed, ready to render", surface_id);
        } else {
            // no buffer - hide window
            window.visible = false;
            tracing::info!("Surface {:?} committed without buffer, hiding", surface_id);
        }
    }
}
```

**What happens:**
- Client commits with buffer → Window marked as visible
- Client commits without buffer → Window hidden
- Window visibility is tracked for rendering decisions

**Note:** Actually reading buffer pixel data is covered in the rendering section (Step 3.1).

### Step 5: Handle Frame Callbacks ✅ IMPLEMENTED

Clients request frame callbacks for vsync/synchronization. We initialize them but defer sending `done()` events:

```rust
// src/handlers.rs
wl_surface::Request::Frame { callback } => {
    // client wants frame callback - initialize it
    // frame callbacks are used for vsync/synchronization
    let _frame_callback = _data_init.init(callback, ());
    tracing::debug!("Surface {:?} requested frame callback", surface_id);
    // TODO: send done event when frame is actually rendered (proper vsync)
    // For now, we defer sending done() until after dispatch completes
    // Sending done() during request handling can cause protocol violations
    // We'll implement proper frame callback handling later
}
```

**Important:**
- **Must initialize**: Call `data_init.init(callback, ())` to create the `WlCallback` resource
- **Can't send during request**: Sending `done()` during request handling violates the protocol
- **Future improvement**: Store callbacks and send `done()` after rendering with proper timing

### Step 6: Handle Shared Memory Pools ✅ IMPLEMENTED

When clients create shared memory pools, we track them and keep them alive for buffer reading:

```rust
// src/handlers.rs
wl_shm::Request::CreatePool { id, fd, size } => {
    let pool = data_init.init(id, ());
    let pool_id = pool.id();
    
    // duplicate the file descriptor (client may close it)
    use std::os::unix::io::AsRawFd;
    let fd_raw = fd.as_raw_fd();
    let dup_fd = unsafe { libc::dup(fd_raw) };
    if dup_fd < 0 {
        tracing::error!("Failed to duplicate fd: {}", std::io::Error::last_os_error());
    } else {
        use std::os::unix::io::FromRawFd;
        state.shm_pools.insert(pool_id, ShmPool {
            fd: unsafe { std::os::unix::io::OwnedFd::from_raw_fd(dup_fd).as_raw_fd() },
            size,
        });
    }
}

// When client destroys pool:
wl_shm_pool::Request::Destroy => {
    // NOTE: Don't clean up the pool immediately!
    // The client may destroy the pool after creating buffers from it,
    // but we still need to read from those buffers.
    // We'll clean up pools when all their buffers are destroyed.
    // For now, just log - we'll implement proper cleanup later
    tracing::debug!("Pool {} marked for cleanup (keeping for buffer access)", pool_id);
}
```

**Key points:**
- **Duplicate FD**: Use `libc::dup()` to create our own copy of the file descriptor
- **Keep pools alive**: Don't destroy pools immediately - buffers may still reference them
- **Future improvement**: Implement reference counting to clean up pools when all buffers are gone

---

## Window Tracking and Management

### Option A: Using wayland-server Directly

With `wayland-server`, you manually track windows and their state.

### Option B: Using Smithay (mwm's Approach)

With Smithay, window tracking is handled by `Space<Window>`:

```rust
// mwm/src/state.rs
use smithay::desktop::{Space, Window};

pub struct State {
    pub space: Space<Window>,
    // ... other state
}

// mwm/src/main.rs
// Create space for window management
let space = Space::<Window>::default();

// When a new toplevel is created (in XdgShellHandler::new_toplevel):
impl XdgShellHandler for State {
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Create a Window from the toplevel surface
        let window = Window::new(surface);
        
        // Add window to space at position (x, y)
        self.space.map_element(window, (x, y), false);
        
        // Window is now tracked and ready to render!
    }
}

// Get window geometry
if let Some(geo) = space.element_geometry(&window) {
    // geo.loc is the position
    // geo.size is the size
}

// Find window under pointer
if let Some((window, location)) = space.element_under(pointer_location) {
    // Window is under the pointer at location
}

// Raise window to top
space.raise_element(&window, true);

// Get all windows
for window in space.elements() {
    // Process each window
}
```

**What `Space<Window>` provides:**
- ✅ Automatic window tracking
- ✅ Window positioning and geometry
- ✅ Z-order management (raising/lowering)
- ✅ Hit testing (finding windows under pointer)
- ✅ Damage tracking integration
- ✅ Frame callback management

**You just need to:**
- Create `Window` from `ToplevelSurface` when `new_toplevel()` is called
- Add window to space with `space.map_element()`
- Smithay handles the rest!

### Step 1: Track XDG Toplevel Windows ✅ IMPLEMENTED

When a client creates an XDG toplevel, we create a window and track relationships:

```rust
// src/handlers.rs
// In Dispatch<XdgWmBase> for GetXdgSurface:
xdg_wm_base::Request::GetXdgSurface { id, surface } => {
    let wl_surface_id = surface.id();
    tracing::info!("Client requested xdg_surface for surface {:?}", wl_surface_id);
    
    let xdg_surface = data_init.init(id, ());
    let xdg_surface_id = xdg_surface.id();
    
    // track relationship: xdg_surface_id -> wl_surface_id
    state.xdg_surfaces.insert(xdg_surface_id, wl_surface_id.clone());
    
    // ensure window exists for this surface
    state.get_or_create_window(wl_surface_id);
}

// In Dispatch<XdgSurface> for GetToplevel:
xdg_surface::Request::GetToplevel { id } => {
    tracing::info!("Client requested xdg_toplevel (window)");
    
    let toplevel = data_init.init(id, ());
    let toplevel_id = toplevel.id();
    
    // track relationship: toplevel_id -> xdg_surface_id
    state.toplevels.insert(toplevel_id, xdg_surface_id.clone());
    
    // get wl_surface_id from xdg_surface
    if let Some(wl_surface_id) = state.xdg_surfaces.get(&xdg_surface_id).cloned() {
        // get or create window
        let window = state.get_or_create_window(wl_surface_id);
        
        // set initial size (will be updated when client acknowledges configure)
        window.width = 1920;
        window.height = 1080;
    }
    
    // send initial configure event
    toplevel.configure(1920, 1080, vec![]);
}
```

**Relationships tracked:**
- `xdg_surfaces`: Maps `xdg_surface_id` → `wl_surface_id`
- `toplevels`: Maps `toplevel_id` → `xdg_surface_id`
- Chain: `toplevel_id` → `xdg_surface_id` → `wl_surface_id` → `Window`

### Step 2: Update Window on Configure ✅ IMPLEMENTED

When we send a configure event, we set the initial window size:

```rust
// In Dispatch<XdgSurface> for GetToplevel:
// get wl_surface_id from xdg_surface
if let Some(wl_surface_id) = state.xdg_surfaces.get(&xdg_surface_id).cloned() {
    let window = state.get_or_create_window(wl_surface_id);
    
    // set initial size (will be updated when client acknowledges configure)
    window.width = 1920;
    window.height = 1080;
}

// send initial configure event
toplevel.configure(1920, 1080, vec![]);
```

**Also handles SetWindowGeometry:**
```rust
// In Dispatch<XdgSurface>:
xdg_surface::Request::SetWindowGeometry { x, y, width, height } => {
    // get wl_surface_id from xdg_surface
    if let Some(wl_surface_id) = state.xdg_surfaces.get(&xdg_surface_id).cloned() {
        if let Some(window) = state.windows.get_mut(&wl_surface_id) {
            window.x = x;
            window.y = y;
            window.width = width as u32;
            window.height = height as u32;
        }
    }
}
```

### Step 3: Handle Window Title ✅ IMPLEMENTED

When client sets title or app_id, we store it:

```rust
// In Dispatch<XdgToplevel>:
let toplevel_id = resource.id();

// get wl_surface_id via toplevel -> xdg_surface -> wl_surface chain
let wl_surface_id = state.toplevels.get(&toplevel_id)
    .and_then(|xdg_surface_id| state.xdg_surfaces.get(xdg_surface_id))
    .cloned();

match request {
    xdg_toplevel::Request::SetTitle { title } => {
        tracing::info!("Window title: {}", title);
        
        if let Some(surface_id) = wl_surface_id {
            if let Some(window) = state.windows.get_mut(&surface_id) {
                window.title = Some(title);
            }
        }
    }
    xdg_toplevel::Request::SetAppId { app_id } => {
        tracing::info!("Window app ID: {}", app_id);
        
        if let Some(surface_id) = wl_surface_id {
            if let Some(window) = state.windows.get_mut(&surface_id) {
                window.app_id = Some(app_id);
            }
        }
    }
    // ... other requests
}
```

**What we track:**
- Window title (from `SetTitle`)
- Application ID (from `SetAppId`)
- Both stored in `Window` struct for easy access

---

## Rendering Surfaces to Screen ✅ IMPLEMENTED

**Status:** Basic window rendering is now working! You'll see a compositor window with placeholder rectangles for client windows.

### Option A: Using wayland-server Directly

With `wayland-server`, you manually handle rendering with wgpu or softbuffer.

### Option B: Using Smithay (mwm's Approach)

With Smithay, rendering is handled automatically using `render_output()` and render elements:

```rust
// mwm/src/main.rs
use smithay::backend::{
    renderer::gles::GlesRenderer,
    winit::WinitGraphicsBackend,
};
use smithay::desktop::space::render_output;
use smithay::output::OutputDamageTracker;
use smithay::render_elements;

// Initialize backend
let (mut backend, mut winit) = winit::init::<GlesRenderer>().unwrap();

// Create output damage tracker for efficient redraws
let mut output_damage_tracker = OutputDamageTracker::from_output(&output);

// In your render loop (timer callback):
let mut elements = Vec::<MyRenderElement>::new();

// 1. Add pointer/cursor elements
elements.extend(pointer_element.render_elements::<MyRenderElement>(
    backend.renderer(),
    cursor_pos_scaled,
    scale,
    1.0,
));

// 2. Add window elements from space
// This automatically renders all wayland surfaces!
elements.extend(
    state.workspaces.render_elements(&state.space, backend.renderer()),
);

// 3. Get buffer age for damage tracking
let age = backend.buffer_age().unwrap_or(0);

// 4. Render with damage tracking (only redraws damaged areas)
output_damage_tracker
    .render_output(backend.renderer(), age, &elements, [0.1, 0.0, 0.0, 1.0])
    .unwrap();

// 5. Render output (handles all the complexity)
render_output::<_, MyRenderElement, _, _>(
    &output,
    backend.renderer(),
    1.0,  // scale
    age,
    [&state.space],  // spaces to render
    elements.as_slice(),  // render elements
    &mut output_damage_tracker,  // damage tracker
    [0.1, 0.0, 0.0, 1.0],  // background color
)
.unwrap();

// 6. Submit the back buffer to the display
backend.submit(None).unwrap();

// 7. Send frame callbacks to clients (for vsync)
state.space.elements().for_each(|window| {
    window.send_frame(
        &output,
        start_time.elapsed(),
        Some(Duration::ZERO),
        |_, _| Some(output.clone()),
    );
});
```

**What `render_output()` does automatically:**
- ✅ Reads buffers from all wayland surfaces
- ✅ Handles different buffer types (shm, drm, dmabuf)
- ✅ Converts pixel formats
- ✅ Renders windows in correct Z-order
- ✅ Handles damage tracking (only redraws changed areas)
- ✅ Manages frame callbacks for vsync
- ✅ Handles scaling and transforms

**Window rendering implementation (mwm/src/workspace.rs):**
```rust
pub fn render_elements(
    &self,
    space: &Space<Window>,
    renderer: &GlesRenderer,
) -> Vec<MyRenderElement> {
    let mut elements = vec![];
    
    // Render all windows in the active workspace
    for window in windows.iter().filter(|w| !w.geometry().is_empty()) {
        if let Some(geo) = space.element_geometry(window) {
            // Get render elements from the wayland surface
            // Smithay automatically reads the buffer!
            let surface_elements = render_elements_from_surface_tree(
                renderer,
                window.toplevel().wl_surface(),
                geo.loc.to_f64(),
                scale,
                1.0,
            );
            
            elements.extend(surface_elements.into_iter().map(E::from));
            
            // Optionally add window border
            let border_element = BorderShader::element(
                renderer,
                geo,
                1.0,
                border_color,
            );
            elements.push(border_element.into());
        }
    }
    
    elements
}
```

**What you need to implement:**
1. `AsRenderElements` trait for your window type
2. Call `render_elements_from_surface_tree()` with the wayland surface
3. Add elements to the render list
4. Call `render_output()` - Smithay does the rest!

**Pros:**
- ✅ Very simple - just provide render elements
- ✅ Automatic buffer reading and format conversion
- ✅ Efficient damage tracking
- ✅ Frame callback management
- ✅ Works with OpenGL ES (GlesRenderer)

**Cons:**
- ❌ Currently uses OpenGL ES (not wgpu)
- ❌ Less control over rendering internals
- ❌ Requires Smithay

**Note:** If you want to use wgpu with Smithay, you'd need to implement the `Renderer` trait for wgpu, or use wgpu directly (see Option C below).

### Option C: Hybrid Approach - Smithay + wgpu ✅ IMPLEMENTED

This is what we implemented! Use Smithay for window management (`Space<Window>`) but wgpu for rendering:

```rust
// src/main.rs
use smithay::desktop::{Space, Window};
use smithay::wayland::shell::xdg::{XdgShellHandler, ToplevelSurface};
use wgpu::*;
use winit::application::ApplicationHandler;

// State with Smithay's Space for window management
struct State {
    space: Space<Window>,
    // ... other smithay state
}

// Implement XdgShellHandler to track windows
impl XdgShellHandler for State {
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        tracing::info!("New toplevel window created");
        #[allow(deprecated)]
        let window = Window::new(surface);
        
        // Add window to space (Smithay manages it)
        self.space.map_element(window, (0, 0), false);
    }
}

// Wgpu renderer (separate from Smithay's renderer)
struct Renderer {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    size: winit::dpi::PhysicalSize<u32>,
    _window: Arc<WinitWindow>,
}

impl Renderer {
    fn new(window: Arc<WinitWindow>) -> Self {
        let size = window.inner_size();
        let instance = Instance::new(&InstanceDescriptor {
            backends: Backends::PRIMARY,
            ..Default::default()
        });
        
        let surface = instance.create_surface(window.clone()).unwrap();
        
        let adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })).expect("Failed to find adapter");
        
        let (device, queue) = block_on(adapter.request_device(
            &DeviceDescriptor {
                label: Some("MATTLAND Device"),
                required_features: Features::empty(),
                required_limits: Limits::default(),
                experimental_features: ExperimentalFeatures::default(),
                memory_hints: MemoryHints::default(),
                trace: Trace::default(),
            },
        )).expect("Failed to create device");
        
        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);
        
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width,
            height: size.height,
            present_mode: surface_caps.present_modes[0],
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        
        Self {
            surface,
            device,
            queue,
            config,
            size,
            _window: window,
        }
    }
    
    fn render(&mut self, windows: &[Window]) {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(_) => return,
        };
        
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });
        
        {
            let mut render_pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            
            // Read buffers from windows and render as textures
            // Implementation details below
        }
        
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
    }
}

// Application handler using winit
impl ApplicationHandler for CompositorApp {
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => {
                // Accept new wayland clients
                while let Ok(stream) = self.socket_rx.try_recv() {
                    self.display.lock().unwrap()
                        .handle()
                        .insert_client(stream, Arc::new(ClientData::default()))
                        .unwrap();
                    tracing::info!("New client connected");
                }
                
                // Dispatch wayland events
                {
                    let mut display = self.display.lock().unwrap();
                    let mut state = self.state.lock().unwrap();
                    display.dispatch_clients(&mut *state).unwrap();
                }
                
                // Get windows from space and render
                let windows: Vec<_> = {
                    let state = self.state.lock().unwrap();
                    state.space.elements().cloned().collect()
                };
                self.renderer.render(&windows);
                
                // Send frame callbacks
                {
                    let state = self.state.lock().unwrap();
                    for win in state.space.elements() {
                        win.send_frame(
                            &self.output,
                            std::time::Duration::ZERO,
                            Some(std::time::Duration::ZERO),
                            |_, _| Some(self.output.clone()),
                        );
                    }
                }
                
                self.window.request_redraw();
            }
            // ... other events
        }
    }
}
```

**What this approach provides:**
- ✅ **Smithay's `Space<Window>`** - Automatic window tracking and management
- ✅ **Smithay's protocol handlers** - All Wayland protocols handled automatically
- ✅ **wgpu rendering** - Modern GPU-accelerated rendering
- ✅ **Full control** - You control the rendering pipeline
- ✅ **Window tracking** - Windows are automatically tracked when created

**What's implemented:**
- ✅ **Buffer reading** - Read pixel data from wayland surfaces before `on_commit_buffer_handler` consumes it
- ✅ **Buffer storage** - Store buffers using `ObjectId` as key for stable lookup
- ✅ **Texture creation** - Create wgpu textures from window buffers
- ✅ **Texture rendering** - Render textures at window positions as fullscreen quads
- ✅ **Real-time updates** - Screen updates when buffers change
- ✅ **Pixel format conversion** - Handles XRGB8888/ARGB8888 to BGRA conversion

**Current status:**
- ✅ Windows are tracked when clients create toplevels
- ✅ Window geometry is available via `window.geometry()`
- ✅ Frame callbacks are sent to clients
- ✅ Buffers are read and stored when surfaces commit
- ✅ Textures are created and rendered each frame
- ✅ Screen updates in real-time as clients draw new content

**Pros:**
- ✅ Best of both worlds - Smithay's window management + wgpu rendering
- ✅ Modern rendering API
- ✅ Full control over rendering
- ✅ Automatic window tracking

**Cons:**
- ❌ More code than pure Smithay approach (but you have full control)
- ❌ Need to handle texture lifecycle (creating new textures each frame currently)
- ❌ No texture caching yet (textures are recreated each frame - can be optimized later)

### Step 1: Choose Rendering Backend ✅ IMPLEMENTED

**Current Implementation: wgpu (GPU-accelerated)** ✅
- Using `wgpu = "0.20"` with `pollster = "0.3"`
- GPU-accelerated rendering (Vulkan/Metal/DX12)
- Window appears and renders correctly
- Real-time updates work when clients draw new content
- See [Alternative 2: Using wgpu](#alternative-2-using-wgpu-gpu-accelerated-rendering--implemented) section below for full implementation details

### Reading Buffers from Surfaces ✅ IMPLEMENTED

**Key Implementation Details:**

1. **Read buffer BEFORE `on_commit_buffer_handler`**: The `on_commit_buffer_handler` function **consumes** the buffer from `SurfaceAttributes`, so we must read it first:

```rust
fn commit(&mut self, surface: &WlSurface) {
    // Read buffer from pending state BEFORE on_commit_buffer_handler consumes it
    let buffer_data = with_states(surface, |states| {
        let mut cached_state = states.cached_state.get::<SurfaceAttributes>();
        
        // Always read from pending first (new buffer being committed)
        // Only read from current if pending is empty
        let surface_attrs = if cached_state.pending().buffer.is_some() {
            cached_state.pending()  // NEW buffer
        } else if cached_state.current().buffer.is_some() {
            cached_state.current()  // Reusing existing buffer
        } else {
            return None;
        };
        
        // Extract the WlBuffer from BufferAssignment
        if let Some(BufferAssignment::NewBuffer(wl_buffer)) = surface_attrs.buffer.as_ref() {
            // Read buffer contents using Smithay's helper
            let mut pixels_result: Option<WindowPixels> = None;
            with_buffer_contents(wl_buffer, |ptr: *const u8, len: usize, metadata: BufferData| {
                let width = metadata.width as u32;
                let height = metadata.height as u32;
                let stride = metadata.stride as usize;
                
                // Convert pixel data from Wayland format to wgpu format
                // Wayland SHM buffers: XRGB8888 or ARGB8888
                // On little-endian: stored as BGRA in memory
                // wgpu expects: BGRA
                let mut pixels = Vec::with_capacity((width * height * 4) as usize);
                
                unsafe {
                    let data = std::slice::from_raw_parts(ptr, len);
                    for y in 0..height {
                        let row_start = (y as usize) * stride;
                        for x in 0..width {
                            let offset = row_start + (x as usize * 4);
                            if offset + 4 <= data.len() {
                                let b = data[offset];
                                let g = data[offset + 1];
                                let r = data[offset + 2];
                                let a_or_x = data[offset + 3];
                                
                                // If 4th byte is 0, it's XRGB8888 (X=unused), set alpha to 255
                                let a = if a_or_x == 0 { 255 } else { a_or_x };
                                
                                pixels.push(b);
                                pixels.push(g);
                                pixels.push(r);
                                pixels.push(a);
                            }
                        }
                    }
                }
                
                pixels_result = Some(WindowPixels { data: pixels, width, height });
            });
            
            pixels_result
        } else {
            None
        }
    });
    
    // Store buffer using ObjectId as key (stable identifier)
    if let Some(pixels) = buffer_data {
        let surface_id = surface.id();
        self.surface_buffers.lock().unwrap().insert(surface_id, pixels);
        *self.needs_redraw.lock().unwrap() = true;
    }
    
    // NOW call on_commit_buffer_handler (it consumes the buffer)
    on_commit_buffer_handler::<Self>(surface);
}
```

2. **Store buffers with ObjectId**: Use `surface.id()` (which returns `ObjectId`) as the HashMap key, not raw pointers:

```rust
struct State {
    surface_buffers: Arc<Mutex<HashMap<ObjectId, WindowPixels>>>,
}

// Store buffer
let surface_id = surface.id();
self.surface_buffers.lock().unwrap().insert(surface_id, pixels);
```

3. **Pixel format conversion**: Wayland SHM buffers are XRGB8888 or ARGB8888, which on little-endian systems are stored in memory as BGRA bytes. wgpu expects BGRA, so we can copy directly (with alpha handling).

### Creating Textures and Rendering ✅ IMPLEMENTED

**Rendering Implementation:**

```rust
fn render(&mut self, windows: &[Window], state: &State) {
    let frame = self.surface.get_current_texture().unwrap();
    let view = frame.texture.create_view(&TextureViewDescriptor::default());
    let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Render Encoder"),
    });
    
    // Collect window buffers
    let mut window_textures = Vec::new();
    for window in windows {
        if let Some(toplevel) = window.toplevel() {
            let surface = toplevel.wl_surface();
            let surface_id = surface.id();
            if let Some(pixels) = state.surface_buffers.lock().unwrap().get(&surface_id).cloned() {
                window_textures.push((window.geometry(), pixels));
            }
        }
    }
    
    // Create textures and upload data BEFORE render pass
    let mut texture_bind_groups = Vec::new();
    for (geo, pixels) in &window_textures {
        // Create texture
        let texture = self.device.create_texture(&TextureDescriptor {
            size: Extent3d { width: pixels.width, height: pixels.height, depth_or_array_layers: 1 },
            format: TextureFormat::Bgra8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            // ... other fields
        });
        
        // Upload pixel data
        self.queue.write_texture(
            texture.as_image_copy(),
            &pixels.data,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pixels.width * 4),
                rows_per_image: Some(pixels.height),
            },
            Extent3d { width: pixels.width, height: pixels.height, depth_or_array_layers: 1 },
        );
        
        // Create bind group
        let texture_view = texture.create_view(&TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&BindGroupDescriptor {
            layout: &self.bind_group_layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&texture_view) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.sampler) },
            ],
        });
        
        texture_bind_groups.push((geo.clone(), bind_group));
    }
    
    // Render
    {
        let mut render_pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                ops: Operations { load: LoadOp::Clear(Color { r: 0.1, g: 0.1, b: 0.1, a: 1.0 }), store: StoreOp::Store },
                // ...
            })],
            // ...
        });
        
        render_pass.set_pipeline(&self.render_pipeline);
        for (geo, bind_group) in &texture_bind_groups {
            render_pass.set_bind_group(0, bind_group, &[]);
            render_pass.draw(0..6, 0..1); // Fullscreen quad
        }
    }
    
    self.queue.submit(std::iter::once(encoder.finish()));
    frame.present();
}
```

**Key Points:**
- Textures are created each frame (can be optimized with caching later)
- Pixel data is uploaded using `queue.write_texture()` before the render pass
- Windows are rendered as fullscreen textured quads (position/size handling can be added later)
- Render happens in `RedrawRequested` event when `needs_redraw` is true or events were processed

**Previous Implementation: softbuffer (software rendering)**
- Was using `winit = "0.30.12"` + `softbuffer = "0.4.8"`
- Simple to set up, no GPU requirements
- Good for learning, but slower
- Can be switched back by changing `src/renderer.rs` implementation

### Step 2: Initialize Winit Window ✅ IMPLEMENTED

We've created a renderer module (`src/renderer.rs`) that creates a winit window:

```rust
// src/renderer.rs
use winit::window::{Window, WindowId};
use softbuffer::{Context, Surface};
use crate::window::Window as CompositorWindow;
use wayland_server::backend::ObjectId;
use std::rc::Rc;
use std::num::NonZeroU32;

pub struct Renderer {
    window: Rc<Window>,
    context: Context<Rc<Window>>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    width: u32,
    height: u32,
    needs_redraw: bool,
}

impl Renderer {
    pub fn new(window: Window) -> Self {
        let size = window.inner_size();
        let window_rc = Rc::new(window);
        
        // create softbuffer context and surface
        let context = unsafe { Context::new(window_rc.clone()).unwrap() };
        let mut surface = unsafe { Surface::new(&context, window_rc.clone()).unwrap() };
        
        // resize surface to match window size (required before buffer_mut())
        // softbuffer resize takes NonZero<u32> for width and height
        let width = NonZeroU32::new(size.width).expect("Window width must be non-zero");
        let height = NonZeroU32::new(size.height).expect("Window height must be non-zero");
        surface.resize(width, height).unwrap();
        
        Self {
            window: window_rc,
            context,
            surface,
            width: size.width,
            height: size.height,
            needs_redraw: true,
        }
    }
    
    // ... render and helper methods
}
```

**Important details:**
- Use `Rc<Window>` to share window reference (required by softbuffer API)
- **Must call `surface.resize()` before `buffer_mut()`** - softbuffer requires this
- `resize()` takes `NonZeroU32`, not plain `u32` - convert using `NonZeroU32::new()`
- Track window size and redraw state

### Step 3: Render Windows ✅ IMPLEMENTED (Basic)

We've implemented basic rendering that draws placeholder rectangles for windows:

```rust
// src/renderer.rs
pub fn render(&mut self, windows: &[(ObjectId, &CompositorWindow)]) {
    // get buffer from softbuffer
    let Ok(mut buffer) = self.surface.buffer_mut() else { return; };
    
    // clear to background color (dark gray)
    let bg_color: u32 = 0xFF_1A_1A_1A; // ARGB format
    for pixel in buffer.iter_mut() {
        *pixel = bg_color;
    }
    
    // render windows
    for (_surface_id, window) in windows {
        // skip if window has no size
        if window.width == 0 || window.height == 0 {
            continue;
        }
        
        // show placeholder for all windows with size (even without buffer)
        // this helps debug - we can see windows being created immediately
        let x = window.x.max(0) as u32;
        let y = window.y.max(0) as u32;
        let w = window.width.min(self.width.saturating_sub(x));
        let h = window.height.min(self.height.saturating_sub(y));
        
        if w > 0 && h > 0 {
            // draw a simple colored rectangle as placeholder
            let color = 0xFF_33_66_99; // blue-ish color
            for row in 0..h {
                let start = ((y + row) * self.width + x) as usize;
                let end = start + w as usize;
                if end <= buffer.len() {
                    buffer[start..end].fill(color);
                }
            }
        }
    }
    
    // present
    let _ = buffer.present();
    self.needs_redraw = false;
}
```

**What's happening:**
- Clear screen to dark gray background
- For each window with size > 0, draw a blue rectangle at its position
- **Shows windows even before they attach buffers** - helpful for debugging
- Blue rectangles appear as soon as `GetToplevel` sets the window size
- Present the buffer to display

**Note:** This placeholder rendering has been replaced with actual buffer reading (see Step 3.1 below). Windows now only appear when they have buffers attached.

### Step 3.1: Read Buffer from Wayland ✅ IMPLEMENTED

We've implemented actual buffer reading using shared memory mapping:

```rust
// src/renderer.rs
fn read_buffer_pixels(pool: &ShmPool, buffer_info: &BufferInfo) -> Result<PixelData, String> {
    use std::os::unix::io::AsRawFd;
    
    // calculate buffer size: offset + (stride * height)
    let buffer_size = (buffer_info.offset + buffer_info.stride * buffer_info.height) as usize;
    if buffer_size > pool.size as usize {
        return Err(format!("Buffer size {} exceeds pool size {}", buffer_size, pool.size));
    }
    
    // map the shared memory
    let mmap = unsafe {
        memmap2::MmapOptions::new()
            .len(buffer_size)
            .offset(buffer_info.offset as u64)
            .map(&std::fs::File::from(std::os::unix::io::OwnedFd::from_raw_fd(pool.fd)))
            .map_err(|e| format!("Failed to mmap: {}", e))?
    };
    
    // read pixels (assuming ARGB8888/XRGB8888 format, 4 bytes per pixel)
    let pixel_count = (buffer_info.width * buffer_info.height) as usize;
    let mut data = Vec::with_capacity(pixel_count);
    
    for row in 0..buffer_info.height {
        let row_start = (row * buffer_info.stride) as usize;
        for col in 0..buffer_info.width {
            let pixel_offset = row_start + (col * 4) as usize;
            if pixel_offset + 4 <= mmap.len() {
                // read 4 bytes as u32 (little-endian)
                let pixel = u32::from_le_bytes([
                    mmap[pixel_offset],
                    mmap[pixel_offset + 1],
                    mmap[pixel_offset + 2],
                    mmap[pixel_offset + 3],
                ]);
                data.push(pixel);
            }
        }
    }
    
    Ok(PixelData {
        data,
        width: buffer_info.width,
        height: buffer_info.height,
        stride: buffer_info.stride,
    })
}
```

**Key implementation details:**
- **Pool tracking**: We store `ShmPool` with duplicated file descriptor (using `libc::dup`) in `CompositorState.shm_pools`
- **Buffer metadata**: We store `BufferInfo` (pool_id, offset, width, height, stride, format) in `CompositorState.buffers`
- **Memory mapping**: Use `memmap2::MmapOptions` to map the shared memory file descriptor
- **Pixel reading**: Read pixels row by row, handling stride (bytes per row)
- **Format handling**: Currently assumes ARGB8888/XRGB8888 (4 bytes per pixel)

**Important: Pool cleanup**
- We **don't destroy pools immediately** when the client sends `Destroy` - we keep them alive so we can still read buffers
- Pools are cleaned up when all their buffers are destroyed (TODO: implement reference counting)

**Rendering with actual pixels:**
```rust
// src/renderer.rs - render_with_buffers()
// Only render windows that have buffers attached (no blue placeholder)
for (surface_id, window) in windows {
    if let Some(buffer_id) = &window.buffer {
        if let Some((buffer_info, pool)) = buffer_map.get(buffer_id) {
            if let Ok(pixels) = Self::read_buffer_pixels(pool, buffer_info) {
                // copy pixels to render buffer
                for row in 0..h.min(pixels.height as u32) {
                    for col in 0..w.min(pixels.width as u32) {
                        let src_idx = (row as usize * pixels.width as usize) + col as usize;
                        let dst_idx = ((y + row) * self.width + (x + col)) as usize;
                        if src_idx < pixels.data.len() && dst_idx < buffer.len() {
                            buffer[dst_idx] = pixels.data[src_idx];
                        }
                    }
                }
                continue; // successfully rendered, skip placeholder
            }
        }
    }
    // skip rendering if no buffer (no blue placeholder)
}
```

**What changed:**
- ✅ **No blue placeholder**: Windows only appear when they have buffers attached
- ✅ **Actual pixel data**: Real window content is rendered, not placeholders
- ✅ **Pool persistence**: Pools are kept alive for buffer reading
- ✅ **Deadlock prevention**: Buffer data is collected before rendering (avoids nested locks)

### Step 4: Integrate with Event Loop ✅ IMPLEMENTED

We've integrated rendering with winit's event loop:

```rust
// src/main.rs
// create winit event loop and window
let winit_event_loop = WinitEventLoop::new().unwrap();
let window_attributes = winit::window::Window::default_attributes()
    .with_title("MATTLAND Compositor")
    .with_inner_size(winit::dpi::LogicalSize::new(1920, 1080));
let window = winit_event_loop.create_window(window_attributes).unwrap();

// create renderer
let mut renderer = Renderer::new(window);

// run winit event loop
winit_event_loop.run(move |event, elwt| {
    match event {
        winit::event::Event::WindowEvent { event, window_id } => {
            if window_id == renderer.window_id() {
                match event {
                    winit::event::WindowEvent::CloseRequested => {
                        elwt.exit();
                        return;
                    }
                    winit::event::WindowEvent::RedrawRequested => {
                        renderer.set_needs_redraw(true);
                    }
                    _ => {}
                }
            }
        }
        winit::event::Event::AboutToWait => {
            // check for new wayland clients (non-blocking)
            match socket_for_accept.accept() {
                Ok(Some(stream)) => {
                    let mut handle = display_handle_for_accept.clone();
                    handle.insert_client(stream, Arc::new(()))
                        .expect("Failed to add client");
                }
                _ => {}
            }
            
            // dispatch wayland protocol messages
            let mut display = display_for_dispatch.lock().unwrap();
            let backend = display.backend();
            let mut compositor_state = compositor_state_for_dispatch.lock().unwrap();
            
            backend.dispatch_all_clients(&mut *compositor_state)
                .expect("Failed to dispatch");
            backend.flush(None).expect("Failed to flush");
            
            // collect windows and buffer data BEFORE releasing the lock
            // this avoids deadlock when render() tries to lock again
            // only render windows that have buffers attached (no blue placeholder)
            let windows: Vec<_> = compositor_state.windows
                .iter()
                .filter(|(_, w)| w.width > 0 && w.height > 0 && w.buffer.is_some())
                .map(|(id, w)| (id.clone(), w.clone()))
                .collect();
            
            // collect buffer and pool data we need for rendering
            let buffer_data: Vec<_> = windows.iter()
                .filter_map(|(surface_id, window)| {
                    window.buffer.as_ref().and_then(|buffer_id| {
                        compositor_state.buffers.get(buffer_id).and_then(|buffer_info| {
                            compositor_state.shm_pools.get(&buffer_info.pool_id).map(|pool| {
                                (surface_id.clone(), buffer_id.clone(), buffer_info.clone(), pool.clone())
                            })
                        })
                    })
                })
                .collect();
            
            // release the lock BEFORE rendering (avoid deadlock)
            drop(compositor_state);
            drop(display);
            
            // render with the collected data
            renderer.render_with_buffers(&windows, &buffer_data);
            renderer.set_needs_redraw(false);
            
            // request redraw for next frame (continuous rendering)
            renderer.request_redraw();
        }
        _ => {}
    }
}).expect("Event loop failed");
```

**What's happening:**
- Winit event loop handles window events (close, redraw)
- `AboutToWait` event fires every frame
- We check for new wayland clients
- We dispatch wayland protocol messages
- We render visible windows
- We request redraw for next frame

---

## Running Nested vs TTY

### Nested Mode (Inside Another Compositor) ✅ WORKING

**How it works:**
- Your compositor creates a window (using winit, which connects to parent compositor)
- Clients connect to your compositor (using your socket, e.g., `wayland-6`)
- You render inside that window
- Works alongside your main desktop

**Setup:**
```bash
# Run your compositor
cargo run

# It will show the socket name in logs, e.g.:
# Socket name: wayland-6
# Environment variable set: WAYLAND_DISPLAY=wayland-6

# In another terminal, run a client using your compositor's socket
WAYLAND_DISPLAY=wayland-6 weston-terminal
# or
WAYLAND_DISPLAY=wayland-6 alacritty
```

**Important:** Your compositor automatically sets `WAYLAND_DISPLAY` to its socket, but clients need to explicitly use it when connecting.

**Pros:**
- Easy to test
- Can use existing desktop tools
- Easy to debug
- No special permissions needed

**Cons:**
- Not "real" compositor
- Performance overhead
- Requires another compositor running

### TTY Mode (Direct Hardware)

**How it works:**
- Your compositor takes control of graphics hardware
- Renders directly to monitor
- Full screen control
- True compositor mode

**Setup:**
```bash
# Switch to TTY (Ctrl+Alt+F2)
# Run compositor (needs root or video group)
sudo ./target/debug/mattland-rust

# Or add user to video group:
sudo usermod -a -G video $USER
```

**Requirements:**
- DRM/KMS access
- Video group membership or root
- No other compositor running
- Direct hardware access

**Pros:**
- True compositor experience
- Maximum performance
- Full control
- Production ready

**Cons:**
- More complex
- Requires privileges
- Can break display
- Harder to debug

### Detecting Mode

You can detect which mode to use:

```rust
// Check if we're in a Wayland session
let is_nested = std::env::var("WAYLAND_DISPLAY").is_ok() 
    || std::env::var("XDG_SESSION_TYPE") == Ok("wayland".to_string());

if is_nested {
    // use winit backend
} else {
    // use DRM backend (if implemented)
}
```

---

## Next Steps

After completing this guide, you'll have:
- ✅ **Actual window rendering** - Real pixel data from clients, not placeholders!
- ✅ Surface buffer handling - Reading from shared memory buffers
- ✅ Window tracking - Full window state management
- ✅ Nested mode working (winit window)
- ✅ Winit window displaying compositor output
- ✅ **Windows appear with actual content!**

**What's next:**
1. **Frame Callback Handling** - Send `done()` events after rendering for proper vsync
2. **Input Handling** - Keyboard and pointer events
3. **Window Management** - Move, resize, minimize, maximize
4. **Compositor Features** - Workspaces, tiling, etc.
5. **DRM Backend** - TTY mode support
6. **Performance** - Optimize rendering (only render when needed)

**Current Status:**
- ✅ Windows are tracked and rendered with **actual pixel data**
- ✅ Buffer reading from shared memory works correctly
- ✅ The compositor window displays real client window content
- ✅ **Windows appear correctly without blue placeholders**
- ✅ **Full rendering pipeline is functional!**

**To test:**
1. Run `cargo run` to start the compositor
2. You'll see a window titled "MATTLAND Compositor" (should appear immediately!)
3. In another terminal, run a wayland client (e.g., `WAYLAND_DISPLAY=wayland-6 alacritty`)
   - Note: Use the socket name shown in the logs (e.g., `wayland-6`)
4. You should see the **actual client window content** appear (not blue rectangles!)

**Important Gotchas Fixed:**
- ✅ **WAYLAND_DISPLAY timing**: Don't set it before creating winit window (winit needs parent compositor)
- ✅ **Softbuffer resize**: Must call `surface.resize()` with `NonZeroU32` before `buffer_mut()`
- ✅ **Winit 0.30 API**: Use `ApplicationHandler` with `run_app()`, not the deprecated `run()` method
- ✅ **GlobalDispatch resource init**: Must call `data_init.init(resource, ())` in `GlobalDispatch::bind()` for all globals (see GUIDE_2.md)
- ✅ **Deadlock prevention**: Collect buffer data before releasing locks, use `render_with_buffers()` to avoid nested locks
- ✅ **Pool cleanup**: Don't destroy pools immediately - keep them alive for buffer reading
- ✅ **Frame callbacks**: Defer sending `done()` events (can't send during request handling)
- ✅ **Rendering logic**: Only render windows with buffers attached (no blue placeholder flash)
- ✅ **wl_region initialization**: Must call `data_init.init(id, ())` for `CreateRegion` requests
- ✅ **xdg_surface.configure()**: Must send both `xdg_toplevel.configure()` AND `xdg_surface.configure()` before clients attach buffers

---

## Alternatives

### Alternative 1: Using Smithay's Rendering (mwm's Approach) ✅ RECOMMENDED

This is what mwm uses - Smithay's built-in rendering system with OpenGL ES:

```rust
// mwm/src/main.rs
use smithay::backend::{
    renderer::gles::GlesRenderer,
    winit::WinitGraphicsBackend,
};
use smithay::desktop::space::render_output;
use smithay::output::OutputDamageTracker;

// Initialize backend
let (mut backend, mut winit) = winit::init::<GlesRenderer>().unwrap();

// Create space for window management
let mut space = Space::<Window>::default();

// Create output damage tracker
let mut output_damage_tracker = OutputDamageTracker::from_output(&output);

// Render loop
let mut elements = Vec::<MyRenderElement>::new();
elements.extend(pointer_element.render_elements(renderer));
elements.extend(workspace.render_elements(&space, renderer));

let age = backend.buffer_age().unwrap_or(0);
output_damage_tracker
    .render_output(backend.renderer(), age, &elements, [0.1, 0.0, 0.0, 1.0])
    .unwrap();

render_output::<_, MyRenderElement, _, _>(
    &output,
    backend.renderer(),
    1.0,
    age,
    [&space],
    elements.as_slice(),
    &mut output_damage_tracker,
    [0.1, 0.0, 0.0, 1.0],
)
.unwrap();

backend.submit(None).unwrap();
```

**What Smithay provides:**
- ✅ Automatic buffer reading from wayland surfaces
- ✅ `Space<Window>` for window management
- ✅ `render_elements_from_surface_tree()` for rendering surfaces
- ✅ `OutputDamageTracker` for efficient redraws
- ✅ Frame callback management
- ✅ Works nested and TTY automatically

**Pros:**
- ✅ Much simpler - just provide render elements
- ✅ Handles all buffer management automatically
- ✅ Efficient damage tracking
- ✅ Window management built-in
- ✅ Works nested and TTY

**Cons:**
- ❌ Currently uses OpenGL ES (not wgpu)
- ❌ Less control over rendering internals
- ❌ Requires Smithay

**When to use:**
- You want the simplest approach (like mwm)
- You're okay with OpenGL ES instead of wgpu
- You want automatic buffer management
- You want built-in window management with `Space`

### Alternative 2: Using wgpu (GPU-Accelerated Rendering) ✅ IMPLEMENTED

For GPU-accelerated rendering with modern graphics APIs. **Note:** This is the direct `wayland-server` approach. If you want to use wgpu with Smithay, you'd need to implement the `Renderer` trait for wgpu, or use Smithay's `GlesRenderer` (which uses OpenGL ES, not wgpu).

**Version Used:**
- `wgpu = "28.0.0"` (as specified by user)
- Always check [crates.io/wgpu](https://crates.io/crates/wgpu) for the most recent version

**Dependencies:**
```toml
[dependencies]
wgpu = "28.0.0"  # or latest version
winit = "0.30.12"  # must match your winit version
pollster = "0.3"  # for async runtime (block_on)
```

**Pros:**
- ✅ GPU acceleration (much faster than software rendering)
- ✅ Modern rendering API (WebGPU-based)
- ✅ Cross-platform (Vulkan, Metal, DirectX 12, OpenGL)
- ✅ Hardware-accelerated compositing
- ✅ Better performance for multiple windows
- ✅ Supports advanced rendering features (shaders, effects, etc.)

**Cons:**
- ❌ More complex setup
- ❌ Requires GPU (though has software fallback)
- ❌ Async initialization (needs async runtime)
- ❌ More dependencies

**When to use:**
- Production compositor
- Need high performance
- Multiple windows/complex scenes
- Want GPU-accelerated effects

**Implementation Status:**
- ✅ **wgpu renderer initialized and working** - Successfully finds GPU and creates device
- ✅ **GPU adapter detection** - Supports Vulkan, Metal, DirectX 12, OpenGL
- ✅ **Surface creation and configuration** - Window surface configured correctly
- ✅ **Basic rendering** - Screen clears to dark gray background
- ✅ **Texture creation** - Creates textures from wayland buffer metadata
- ✅ **Pixel format conversion** - Converts ARGB8888 to BGRA bytes for wgpu
- ⏳ **Texture upload** - Pending confirmation of wgpu 28.0.0 `write_texture` API
- ⏳ **Render pipeline** - Need to create shaders and pipeline for texture rendering

**Implementation Overview:**

wgpu uses an async API, so we use `pollster::block_on` for initialization. Here's the actual implementation:

```rust
// src/renderer.rs - wgpu implementation
use wgpu::*;
use winit::window::Window;
use std::sync::Arc;
use pollster::block_on;

pub struct Renderer {
    window: Arc<Window>,
    instance: Instance,
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    size: winit::dpi::PhysicalSize<u32>,
    needs_redraw: bool,
}

impl Renderer {
    pub fn new(window: Window) -> Self {
        let window = Arc::new(window);
        let size = window.inner_size();
        
        // create wgpu instance (wgpu 28.0.0)
        let instance = Instance::new(&InstanceDescriptor {
            backends: Backends::PRIMARY,  // Vulkan, Metal, DX12, etc.
            ..Default::default()
        });
        
        // create surface from window
        let surface = unsafe { instance.create_surface(window.clone()) }.unwrap();
        
        // request adapter (async, so we use block_on)
        let adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,  // allow hardware acceleration
        })).expect("Failed to find an appropriate adapter");
        
        // request device and queue (wgpu 28.0.0 API)
        let (device, queue) = block_on(adapter.request_device(
            &DeviceDescriptor {
                label: Some("MATTLAND Compositor Device"),
                required_features: Features::empty(),
                required_limits: Limits::default(),
                experimental_features: ExperimentalFeatures::default(),
                memory_hints: MemoryHints::default(),
                trace: Trace::default(),
            },
        )).expect("Failed to create device");
        
        // get surface capabilities
        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);
        
        // configure surface
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width,
            height: size.height,
            present_mode: surface_caps.present_modes[0],
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        
        Self {
            window,
            instance,
            surface,
            device,
            queue,
            config,
            size,
            needs_redraw: true,
        }
    }
    
    pub fn render_with_buffers(
        &mut self,
        windows: &[(ObjectId, CompositorWindow)],
        buffer_data: &[(ObjectId, ObjectId, BufferInfo, ShmPool)],
    ) {
        // get next frame
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(_) => {
                tracing::warn!("Failed to get current texture, skipping frame");
                return;
            }
        };
        
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        
        // create command encoder
        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });
        
        // create render pass - clear to dark gray background
        {
            let mut render_pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            
            // TODO: Render wayland buffers as textures
            // Currently we create textures but don't upload/render them yet
            // This requires:
            // 1. Upload pixel data to textures (queue.write_texture with correct wgpu 28.0.0 API)
            // 2. Create render pipeline for 2D texture rendering (shaders)
            // 3. Draw textures at window positions
        }
        
        // render wayland buffers as textures (create textures, upload pending)
        if !windows.is_empty() && !buffer_data.is_empty() {
            let buffer_map: std::collections::HashMap<_, _> = buffer_data.iter()
                .map(|(_surface_id, buffer_id, buffer_info, pool)| {
                    (buffer_id.clone(), (buffer_info.clone(), pool.clone()))
                })
                .collect();
            
            for (surface_id, window) in windows {
                if let Some(buffer_id) = &window.buffer {
                    if let Some((buffer_info, pool)) = buffer_map.get(buffer_id) {
                        if let Ok(pixels) = Self::read_buffer_pixels(pool, buffer_info) {
                            // create texture from pixel data
                            let texture = self.device.create_texture(&TextureDescriptor {
                                size: Extent3d {
                                    width: buffer_info.width as u32,
                                    height: buffer_info.height as u32,
                                    depth_or_array_layers: 1,
                                },
                                mip_level_count: 1,
                                sample_count: 1,
                                dimension: TextureDimension::D2,
                                format: TextureFormat::Bgra8UnormSrgb,
                                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                                label: Some("Wayland Buffer"),
                                view_formats: &[],
                            });
                            
                            // convert pixels to bytes (ARGB to BGRA)
                            let mut bytes = Vec::with_capacity((pixels.width * pixels.height * 4) as usize);
                            for pixel in &pixels.data {
                                bytes.push((pixel & 0xFF) as u8);           // B
                                bytes.push(((pixel >> 8) & 0xFF) as u8);   // G
                                bytes.push(((pixel >> 16) & 0xFF) as u8);  // R
                                bytes.push(((pixel >> 24) & 0xFF) as u8);  // A
                            }
                            
                            // TODO: upload pixel data to texture
                            // wgpu 28.0.0 API - need to confirm correct write_texture signature
                            tracing::debug!("Created texture from wayland buffer {}x{} (upload pending)", 
                                buffer_info.width, buffer_info.height);
                        }
                    }
                }
            }
        }
        
        // submit commands
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        
        self.needs_redraw = false;
    }
}
```
```

**Rendering Wayland Buffers with wgpu:**

The implementation currently:

1. ✅ **Reads pixel data** - Uses the same `read_buffer_pixels()` function as softbuffer
2. ✅ **Creates wgpu textures** - Creates textures from wayland buffer metadata
3. ✅ **Converts pixel format** - Converts ARGB8888 to BGRA bytes for wgpu
4. ⏳ **Uploads to GPU** - Texture upload pending (need to confirm wgpu 28.0.0 `write_texture` API)
5. ⏳ **Renders textures** - Render pipeline and shader implementation pending

**Current Implementation:**
```rust
// Create texture from wayland buffer
let texture = self.device.create_texture(&TextureDescriptor {
    size: Extent3d {
        width: buffer_info.width as u32,
        height: buffer_info.height as u32,
        depth_or_array_layers: 1,
    },
    mip_level_count: 1,
    sample_count: 1,
    dimension: TextureDimension::D2,
    format: TextureFormat::Bgra8UnormSrgb,  // wayland uses BGRA/ARGB
    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    label: Some("Wayland Buffer"),
    view_formats: &[],
});

// Convert ARGB pixels to BGRA bytes
let mut bytes = Vec::with_capacity((pixels.width * pixels.height * 4) as usize);
for pixel in &pixels.data {
    bytes.push((pixel & 0xFF) as u8);           // B
    bytes.push(((pixel >> 8) & 0xFF) as u8);   // G
    bytes.push(((pixel >> 16) & 0xFF) as u8);  // R
    bytes.push(((pixel >> 24) & 0xFF) as u8);  // A
}

// TODO: Upload to GPU using queue.write_texture()
// Need to confirm wgpu 28.0.0 API signature
```

**Next Steps:**
1. Confirm `queue.write_texture()` API for wgpu 28.0.0
2. Create render pipeline with vertex/fragment shaders for 2D texture rendering
3. Draw textures at window positions using the render pipeline

**Full Example Resources:**
- [Learn Wgpu Tutorial](https://sotrh.github.io/learn-wgpu/) - Comprehensive wgpu guide
- [wgpu Examples](https://github.com/gfx-rs/wgpu/tree/master/examples) - Official examples
- [wgpu Documentation](https://docs.rs/wgpu/) - Full API reference

**Migration from softbuffer:**

If you want to switch from softbuffer to wgpu:

1. Replace `softbuffer` dependency with `wgpu` and `pollster` (or `tokio`/`async-std`)
2. Change `Renderer::new()` to use async initialization
3. Replace `surface.buffer_mut()` with `surface.get_current_texture()`
4. Replace pixel-by-pixel rendering with texture-based rendering
5. Add shader code for 2D texture rendering

**Important Notes:**
- wgpu 28.0.0 API differs from earlier versions - check documentation for exact signatures
- `Instance::new()` requires `&InstanceDescriptor` (not owned value)
- `DeviceDescriptor` requires `trace: Trace::default()` field (not `None`)
- `SurfaceConfiguration` requires `desired_maximum_frame_latency: 2` field
- `RenderPassDescriptor` requires `multiview_mask: None` and `depth_slice: None` fields
- Use `Backends::PRIMARY` for hardware acceleration, or `Backends::all()` for all backends
- `force_fallback_adapter: false` allows hardware acceleration (set to `true` for software rendering)

**Current Status:**
- ✅ **Window appears and renders** - Dark gray background visible
- ✅ **wgpu successfully initializes** - Finds GPU adapter (e.g., NVIDIA GeForce RTX 4060)
- ✅ **Device and queue created** - GPU device ready for rendering
- ✅ **Textures created** - Wayland buffers converted to wgpu textures
- ✅ **Pixel data read** - Shared memory buffers read correctly
- ⏳ **Texture upload** - Need to confirm wgpu 28.0.0 `write_texture` API signature
- ⏳ **Render pipeline** - Need to create vertex/fragment shaders for 2D texture rendering
- ⏳ **Texture drawing** - Need to draw textures at window positions in render pass

**Note:** wgpu is significantly more complex but provides much better performance for compositors with multiple windows or complex rendering needs. The current implementation shows the window and clears the screen - full texture rendering requires shaders and render pipeline setup.

### Alternative 3: Using Cairo/Pango

For 2D rendering:

```toml
[dependencies]
cairo-rs = "0.19"
```

**Pros:**
- Simple 2D API
- Text rendering
- Good for UI

**Cons:**
- Software rendering
- Less flexible

---

## Research Areas

**Learn about:**
- **Buffer Management**: How to read pixel data from wayland buffers
- **Memory Mapping**: mmap, shared memory, file descriptors
- **Pixel Formats**: ARGB8888, XRGB8888, stride, etc.
- **Rendering APIs**: OpenGL, Vulkan, wgpu, softbuffer
- **DRM/KMS**: Direct hardware access, modesetting

**Resources:**
- [Wayland Protocol: wl_buffer](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_buffer)
- [Wayland Protocol: wl_shm](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_shm)
- [winit documentation](https://docs.rs/winit/)
- [softbuffer documentation](https://docs.rs/softbuffer/)
- [wgpu documentation](https://docs.rs/wgpu/) - GPU-accelerated rendering
- [Learn Wgpu Tutorial](https://sotrh.github.io/learn-wgpu/) - Comprehensive wgpu guide
- [wgpu Examples](https://github.com/gfx-rs/wgpu/tree/master/examples) - Official examples
- [DRM documentation](https://www.kernel.org/doc/html/latest/gpu/drm-kms.html)
- Search: "wayland buffer reading rust"
- Search: "wayland-server wl_shm_buffer example"
- Search: "wayland compositor rendering tutorial"
- Search: "wgpu wayland compositor rust"

**What to research:**
- How do you read pixels from wl_shm_buffer?
- What is stride and why is it important?
- How do you handle different pixel formats?
- How does DRM/KMS work?
- How do you render efficiently?

---

**Ready to start?** Let's begin with Step 1: Setting up the rendering backend!


