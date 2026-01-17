# Registering Wayland Protocol Globals

This guide continues from GUIDE_1.md. Make sure you've completed all steps in GUIDE_1.md before starting this one.

## Table of Contents

1. [What are Wayland Globals?](#what-are-wayland-globals)
2. [Understanding the Registry](#understanding-the-registry)
3. [Add Dependencies](#add-dependencies)
4. [Registering wl_compositor](#step-3-registering-wl_compositor)
5. [Implementing Surface Creation](#step-4-implementing-surface-creation)
6. [Registering wl_seat](#step-5-registering-wl_seat)
7. [Registering wl_output](#step-6-registering-wl_output)
8. [Registering wl_shm](#step-7-registering-wl_shm)
9. [Registering xdg_wm_base](#step-8-registering-xdg_wm_base)
10. [Registering wl_data_device_manager](#step-9-registering-wl_data_device_manager)
11. [Registering Other Globals](#registering-other-globals) (Optional)

---

## What are Wayland Globals?

**Think of globals as a "menu" that clients can see.**

When a client connects to your compositor, the first thing it does is ask: "What can you do?" The client queries the **registry** (a special global object) to discover what capabilities your compositor supports.

**Globals are like capabilities you advertise:**
- `wl_compositor` → "I can create surfaces (windows)"
- `wl_seat` → "I have input devices (keyboard, mouse)"
- `wl_output` → "I have displays/screens"
- `wl_shm` → "I support shared memory buffers"
- `xdg_wm_base` → "I support XDG window management"
- `wl_data_device_manager` → "I support clipboard & drag & drop"

**Without globals:**
- Clients connect but can't do anything
- They don't know what you support
- No windows can be created

**With globals:**
- Clients discover your capabilities
- They can create surfaces, request input, etc.
- Your compositor becomes useful!

### How mwm Does It (Smithay)

mwm uses Smithay's helpers which make this easier:

```rust
// mwm/src/main.rs
let compositor_state = CompositorState::new::<state::State>(&dh);
let shm_state = ShmState::new::<state::State>(&dh, vec![]);
let output_manager_state = OutputManagerState::new_with_xdg_output::<state::State>(&dh);
let xdg_shell_state = XdgShellState::new::<state::State>(&dh);
let mut seat_state = SeatState::<state::State>::new();
let data_device_state = DataDeviceState::new::<state::State>(&dh);

// Create a seat
let mut seat: Seat<state::State> = seat_state.new_wl_seat(&dh, "mwm_seat");
seat.add_keyboard(Default::default(), 500, 500)?;
seat.add_pointer();
```

**What's happening:**
- Smithay provides helper types (`CompositorState`, `ShmState`, etc.)
- Each helper automatically registers the corresponding global
- Much simpler than doing it manually!

**Pros:**
- Very easy - just create the state object
- Handles all the protocol details
- Well-tested

**Cons:**
- Requires Smithay (more dependencies)
- Less control over the registration
- Harder to understand what's happening

### Our Approach (wayland-server Directly)

We'll use `wayland-server` and `wayland-protocols` directly. This gives us:
- Full control
- Understanding of how it works
- No extra framework dependencies

**But it's more work** - we need to:
1. Add `wayland-protocols` dependency
2. Create global objects manually
3. Implement protocol handlers (Dispatch trait)

---

## Step 1: Understanding the Registry

### What is the Registry?

The **registry** is a special global object that all clients automatically get. It's like a phone book:
- Client: "What globals do you have?"
- Registry: "Here's the list: wl_compositor (version 4), wl_seat (version 7), ..."
- Client: "I want wl_compositor"
- Registry: "Here's the object"

**You don't create the registry** - Wayland provides it automatically. You just register your globals with it.

### How Clients Discover Globals

1. Client connects
2. Client gets the registry (automatic)
3. Client calls `registry.get_registry()` → gets list of globals
4. Client binds to globals it needs
5. Client can now use those globals

**Example flow:**
```
Client: "Give me the registry"
You: "Here's the registry"
Client: "What globals do you have?"
You: "wl_compositor (v4), wl_seat (v7), wl_output (v3)"
Client: "I want wl_compositor"
You: "Here's wl_compositor object"
Client: "Create a surface"
You: [Handle the request]
```

---

## Step 2: Add Dependencies

### What You Need

To register globals with `wayland-server` directly, you need:

```toml
[dependencies]
wayland-server = "0.31.10"
wayland-protocols = { version = "0.31", features = ["server", "unstable_protocols"] }
```

**What each does:**
- `wayland-server`: The server library (you already have this)
- `wayland-protocols`: Protocol definitions (wl_compositor, wl_seat, etc.)
  - `server` feature: Server-side protocol implementations
  - `unstable_protocols`: Unstable/experimental protocols (optional)

### Alternative: Using wayland-protocols-wlr

If you want wlroots-specific protocols:

```toml
[dependencies]
wayland-protocols-wlr = "0.2"
```

**When to use:**
- If you're building a wlroots-based compositor
- If you need wlroots-specific protocols
- Usually not needed for basic compositors

### Research Areas

**Learn about:**
- **Wayland Protocol Versions**: Each global has a version number
- **Protocol Extensions**: Stable vs unstable protocols
- **wayland-protocols crate**: How it generates Rust code from XML

**Resources:**
- [wayland-protocols documentation](https://docs.rs/wayland-protocols/)
- [Wayland Protocol XML](https://gitlab.freedesktop.org/wayland/wayland-protocols)
- Search: "wayland-protocols rust server"
- Search: "wayland global registration rust"

---

## Step 3: Registering wl_compositor

### What is wl_compositor?

`wl_compositor` is the most important global - it's what allows clients to create **surfaces** (windows). Without it, clients can't create any windows at all.

**What it provides:**
- `create_surface` - Creates a new surface (window)
- `create_region` - Creates a region (for damage tracking, etc.)

**Why it's first:**
- Every client needs it
- It's the foundation for everything else
- Without it, your compositor is useless to clients

### How mwm Does It (Smithay)

mwm uses Smithay's `CompositorState`:

```rust
// mwm/src/main.rs
let compositor_state = CompositorState::new::<state::State>(&dh);
```

**That's it!** Smithay handles:
- Creating the global
- Registering it with the display
- Implementing the protocol handlers
- Managing surface state

**What CompositorState does:**
- Automatically registers `wl_compositor` global
- Handles `create_surface` requests
- Manages surface state
- Provides helpers for surface operations

**Using Smithay (Option B - Recommended):**

```rust
use smithay::wayland::compositor::CompositorState;

// In main(), after creating display handle:
let compositor_state = CompositorState::new::<State>(&dh);

// Store it in your State struct:
struct State {
    compositor_state: CompositorState,
    // ... other state
}

// Implement CompositorHandler:
impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientData>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        // Called when client commits a surface
        // Handle surface updates here
    }
}

delegate_compositor!(State);
```

**That's it!** The global is automatically registered. Much simpler than wayland-server directly!

### Our Approach (wayland-server Directly - Option A)

With `wayland-server` directly, we need to:
1. Import the protocol types
2. Create a Global object
3. Implement the Dispatch trait to handle requests
4. Register the global with the display

### Step 3.1: Import Protocol Types

First, add the imports:

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    Dispatch, GlobalDispatch,
};
```

**What each import does:**
- `WlCompositor`: The server-side compositor object type
- `wl_compositor`: The protocol module (for Request enum, etc.)
- `Dispatch`: Trait for handling protocol requests from clients
- `GlobalDispatch`: Trait for handling when clients bind to the global


### Step 3.2: Implement Dispatch Trait

The `Dispatch` trait is how you handle protocol requests. For `wl_compositor`, you need to handle:
- `create_surface` - Client wants to create a surface
- `create_region` - Client wants to create a region

```rust
impl Dispatch<WlCompositor, ()> for CompositorState {
    fn request(
        state: &mut Self,
        client: &wayland_server::Client,
        resource: &WlCompositor,
        request: wl_compositor::Request,
        data: &(),
        dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id: _ } => {
                tracing::info!("Client requested to create a surface");
                // TODO: Create and manage the surface
                // For now, just acknowledge the request
            }
            wl_compositor::Request::CreateRegion { id: _ } => {
                tracing::info!("Client requested to create a region");
                // TODO: Create and manage the region
            }
            _ => {}
        }
    }
}
```

**What's happening:**
- `Dispatch<WlCompositor, ()>`: Handle requests for `WlCompositor` objects
  - The `()` is client data (we'll use this later)
- `request()`: Called when client sends a request
- `CreateSurface { id }`: Client wants to create a surface with this ID
- For now, we just log - we'll implement surface creation later

**Parameter order matters:**
- `state`: Your compositor state
- `client`: The client making the request
- `resource`: The compositor resource
- `request`: The actual request (CreateSurface, CreateRegion, etc.)
- `data`: Client data (we're using `()` for now)
- `dhandle`: Display handle
- `data_init`: For creating new resources

### Step 3.3: Implement GlobalDispatch Trait

Before registering, you need to implement `GlobalDispatch` - this handles when clients bind to your global:

```rust
impl GlobalDispatch<WlCompositor, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlCompositor>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_compositor");
        // Initialize the resource - this is REQUIRED!
        // Without this, you'll get: "Bind callback for interface wl_compositor did not init new instance"
        let _compositor = data_init.init(resource, ());
        tracing::debug!("WlCompositor resource initialized");
    }
}
```

**What's happening:**
- `GlobalDispatch<WlCompositor, ()>`: Handle when clients bind to `WlCompositor` global
- `bind()`: Called when a client requests the global
- **IMPORTANT:** You MUST call `data_init.init(resource, ())` to initialize the resource
- Without this, you'll get: "Bind callback for interface wl_compositor did not init new instance"
- The resource is created by calling `data_init.init()` - this is required!

**Parameter order (IMPORTANT - must match exactly):**
- `state`: Your compositor state
- `handle`: Display handle
- `client`: The client binding to the global
- `resource`: The new compositor resource being created
- `global_data`: User data passed to create_global (we're using `()`) - **comes BEFORE data_init**
- `data_init`: For initializing client data - **comes AFTER global_data**

### Step 3.4: Register the Global

#### Option A: Using wayland-server Directly

Now register it with the display:

```rust
// After creating the display handle
let dh = display.handle();

// Create and register the wl_compositor global
dh.create_global::<CompositorState, WlCompositor, _>(
    4,  // Protocol version (4 is standard for wl_compositor)
    (),
);
```

**What's happening:**
- `dh.create_global()`: Creates and registers a global (method on DisplayHandle)
- `CompositorState`: Your state type (must implement GlobalDispatch) - **first type parameter**
- `WlCompositor`: The type of global - **second type parameter**
- `4`: The protocol version (4 is standard for wl_compositor) - **note: no VERSION constant exists**
- `()`: User data (we'll use this later)

#### Option B: Using Smithay (mwm's Approach)

**No manual registration needed!** Just create the CompositorState:

```rust
use smithay::wayland::compositor::CompositorState;

// After creating display handle
let dh = display.handle();

// Create compositor state - global is automatically registered!
let compositor_state = CompositorState::new::<State>(&dh);

// Store it in your State struct
struct State {
    compositor_state: CompositorState,
    // ...
}
```

**That's it!** Smithay automatically:
- Registers the `wl_compositor` global
- Handles all protocol requests
- Manages surface state

**Where to put this:**
- After creating the display handle
- Before starting the event loop
- Clients will see it when they query the registry

### Complete Example (Simplified)

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    Dispatch, GlobalDispatch,
};

// Handle protocol requests (when client uses the compositor)
impl Dispatch<WlCompositor, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlCompositor,
        request: wl_compositor::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id: _ } => {
                tracing::info!("Surface creation requested");
                // We'll implement this properly in the next step
            }
            wl_compositor::Request::CreateRegion { id: _ } => {
                tracing::info!("Region creation requested");
                // We'll implement this later
            }
            _ => {}
        }
    }
}

// Handle when clients bind to the global
impl GlobalDispatch<WlCompositor, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlCompositor>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_compositor");
        // Initialize the resource - this is REQUIRED!
        let _compositor = data_init.init(resource, ());
        tracing::debug!("WlCompositor resource initialized");
    }
}

// In main(), after creating display_handle:
display_handle.create_global::<CompositorState, WlCompositor, _>(4, ());
// Note: 4 is the standard version for wl_compositor
```

### Alternatives

#### Option 1: Using Smithay (mwm's way)

```rust
use smithay::wayland::compositor::CompositorState;

let compositor_state = CompositorState::new::<State>(&display_handle);
// That's it! Global is registered automatically
```

**Pros:**
- Very simple
- Handles everything
- Well-tested

**Cons:**
- Requires Smithay
- Less control

#### Option 2: Dynamic Global Management

You can also store the global handle to manage it later:

```rust
// Store the global handle (if you need to remove it later)
let compositor_global = display_handle.create_global::<CompositorState, WlCompositor, _>(
    4,
    (),
);

// Later, you can remove it:
// compositor_global.remove();
```

**Pros:**
- Can remove globals dynamically
- More control over lifecycle

**Cons:**
- Usually not needed
- More code if you don't need it

### Research Areas

**Learn about:**
- **Dispatch Trait**: How protocol requests are handled
- **Global Objects**: How globals are advertised to clients
- **Protocol Versions**: What version to use and why
- **Surface Creation**: What happens when a surface is created

**Resources:**
- [wayland-server Dispatch documentation](https://docs.rs/wayland-server/latest/wayland_server/trait.Dispatch.html)
- [wayland-server Global documentation](https://docs.rs/wayland-server/latest/wayland_server/struct.Global.html)
- [Wayland Protocol: wl_compositor](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_compositor)
- Search: "wayland-server rust Dispatch trait example"
- Search: "wayland-server register global rust"
- Search: "wl_compositor protocol specification"

**What to research:**
- How does the Dispatch trait work?
- What is a protocol version?
- How do clients bind to globals?
- What happens when a client creates a surface?

---

## Step 4: Implementing Surface Creation

### What is a Surface?

A **surface** is the fundamental building block of windows in Wayland. Think of it as a canvas that clients can draw on:

- **Surface** = A rectangular area that can display content
- **Buffer** = The actual pixel data (attached to the surface)
- **Commit** = When the client says "I'm done drawing, show this"

**The lifecycle:**
1. Client: "Create a surface" → You create `wl_surface`
2. Client: "Attach buffer with my pixels" → Surface gets buffer
3. Client: "Commit" → Surface is ready to display
4. You: Render the surface to the screen

**Without surfaces:**
- Clients can't create windows
- No way to display content
- Your compositor is useless

**With surfaces:**
- Clients can create windows
- You can track and manage windows
- You can render them to outputs

### How mwm Does It (Smithay)

mwm uses Smithay's `CompositorState` which automatically handles everything:

```rust
// mwm/src/main.rs
let compositor_state = CompositorState::new::<state::State>(&dh);

// Later, when a surface is created, Smithay automatically:
// - Creates the WlSurface resource
// - Tracks it in CompositorState
// - Provides callbacks for surface events (commit, attach, etc.)
```

**What Smithay does automatically:**
- Creates surface resources when clients request them
- Tracks all surfaces
- Handles `attach`, `commit`, `damage` requests
- Provides helpers for surface operations
- Manages surface state

**mwm's surface handling:**
```rust
// mwm/src/state.rs
impl CompositorHandler for State {
    fn commit(&mut self, surface: &WlSurface) {
        // Called when client commits a surface
        // mwm updates window state, handles buffer, etc.
    }
}
```

**Pros:**
- Very simple - just implement callbacks
- Handles all protocol details
- Well-tested and robust

**Cons:**
- Requires Smithay
- Less control over the process
- Harder to understand what's happening

### Our Approach (wayland-server Directly)

With `wayland-server` directly, we need to:
1. Import `WlSurface` protocol types
2. Use `data_init` to create the surface resource
3. Implement `Dispatch` for `WlSurface` to handle requests
4. Store surfaces in our state (optional, but useful)

### Step 4.1: Import WlSurface Types

Add the import for surface protocol:

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    protocol::wl_surface::{self, WlSurface},
    Dispatch, GlobalDispatch, Resource,
};
use wayland_server::backend::ObjectId;
use std::collections::HashSet;
```

**What each import does:**
- `WlSurface`: The server-side surface object type
- `wl_surface`: The protocol module (for Request enum, etc.)
- `Resource`: Trait that provides the `id()` method to get ObjectId from resources
- `ObjectId`: The type for tracking surface IDs
- `HashSet`: For storing surface IDs

### Step 4.2: Create the Surface Resource

When a client requests `create_surface`, we need to actually create the `WlSurface` resource. This is done using `data_init`:

```rust
impl Dispatch<WlCompositor, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlCompositor,
        request: wl_compositor::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                tracing::info!("Client requested to create a surface");
                
                // Create the WlSurface resource
                // id is a New<WlSurface> - we initialize it to create the actual surface
                let surface = data_init.init(id, ());
                
                // Get the ObjectId from the surface using the Resource trait
                let surface_id = surface.id();
                state.surfaces.insert(surface_id);
                
                tracing::debug!("Surface created. Total: {}", state.surfaces.len());
                // The surface is now available to the client
            }
            wl_compositor::Request::CreateRegion { id: _ } => {
                tracing::info!("Client requested to create a region");
                // We'll implement regions later
            }
            _ => {}
        }
    }
}
```

**What's happening:**
- `CreateSurface { id }`: The client provides an `id` for the new surface
- `data_init.init(id, ())`: Creates a new `WlSurface` resource with that `id`
  - The `()` is user data (we'll use this later to store surface state)
- The surface is automatically registered with the client
- The client can now use this surface

**Important:** The `id` comes from the client - it's the object ID the client wants to use for this surface.

### Step 4.3: Implement Dispatch for WlSurface

Now we need to handle surface requests (attach, commit, damage, etc.):

```rust
impl Dispatch<WlSurface, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlSurface,
        request: wl_surface::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Attach { buffer, x, y } => {
                tracing::info!("Surface attach: buffer={:?}, x={}, y={}", buffer, x, y);
                // TODO: Store the buffer for rendering
            }
            wl_surface::Request::Damage { x, y, width, height } => {
                tracing::debug!("Surface damage: x={}, y={}, width={}, height={}", x, y, width, height);
                // TODO: Track damaged regions for efficient rendering
            }
            wl_surface::Request::Commit => {
                tracing::info!("Surface commit");
                // TODO: Apply pending state, render the surface
            }
            wl_surface::Request::SetBufferTransform { transform } => {
                tracing::debug!("Surface buffer transform: {:?}", transform);
                // TODO: Store transform for rendering
            }
            wl_surface::Request::SetBufferScale { scale } => {
                tracing::debug!("Surface buffer scale: {}", scale);
                // TODO: Store scale for rendering
            }
            wl_surface::Request::DamageBuffer { x, y, width, height } => {
                tracing::debug!("Surface buffer damage: x={}, y={}, width={}, height={}", x, y, width, height);
                // TODO: Track buffer damage
            }
            wl_surface::Request::Offset { x, y } => {
                tracing::debug!("Surface offset: x={}, y={}", x, y);
                // TODO: Store offset for rendering
            }
            _ => {
                tracing::debug!("Unhandled surface request: {:?}", request);
            }
        }
    }
}
```

**What each request does:**
- `Attach`: Client attaches a buffer (pixel data) to the surface
- `Damage`: Client marks which parts of the surface changed
- `Commit`: Client says "I'm done, apply all pending changes"
- `SetBufferTransform`: Client sets rotation/flip transform
- `SetBufferScale`: Client sets scale factor (for HiDPI)
- `DamageBuffer`: Client marks buffer damage (different from surface damage)
- `Offset`: Client sets buffer offset

**For now:**
- We just log these requests
- We'll implement proper handling in later steps
- The important thing is that surfaces are being created!

### Step 4.4: Store Surfaces (Optional but Recommended)

It's useful to track surfaces in your state. For now, we can use a simple counter or store surface references. Here's a simple approach:

```rust
use std::collections::HashSet;
use wayland_server::backend::ObjectId;

#[derive(Debug)]
struct CompositorState {
    surfaces: HashSet<ObjectId>,
}

impl CompositorState {
    fn new() -> Self {
        Self {
            surfaces: HashSet::new(),
        }
    }
}
```

Then when creating a surface:

```rust
wl_compositor::Request::CreateSurface { id } => {
    tracing::info!("Client requested to create a surface");
    
    let surface = data_init.init(id, ());
    
    // Get the ObjectId from the surface using the Resource trait
    use wayland_server::Resource;
    let surface_id = surface.id();
    state.surfaces.insert(surface_id);
    
    tracing::debug!("Surface created. Total: {}", state.surfaces.len());
}
```

**Why track surfaces:**
- Know how many surfaces exist
- Track specific surfaces by ID
- Useful for debugging
- Can implement cleanup later
- Can iterate over surfaces for rendering (advanced)

**Note:** We use `HashSet<ObjectId>` to store surface IDs. The `Resource` trait provides the `id()` method to get the ObjectId from any resource. The surface itself is managed by wayland-server - we just track its ID.

### Complete Example

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    protocol::wl_surface::{self, WlSurface},
    Dispatch, GlobalDispatch, Resource,
};
use wayland_server::backend::ObjectId;
use std::collections::HashSet;

#[derive(Debug)]
struct CompositorState {
    surfaces: HashSet<ObjectId>,
}

impl CompositorState {
    fn new() -> Self {
        Self {
            surfaces: HashSet::new(),
        }
    }
}

// Handle compositor requests
impl Dispatch<WlCompositor, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlCompositor,
        request: wl_compositor::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                tracing::info!("Creating surface");
                let surface = data_init.init(id, ());
                // Get the ObjectId from the surface
                let surface_id = surface.id();
                state.surfaces.insert(surface_id);
                tracing::debug!("Surface created. Total: {}", state.surfaces.len());
            }
            wl_compositor::Request::CreateRegion { id: _ } => {
                tracing::info!("Region creation requested (not implemented yet)");
            }
            _ => {}
        }
    }
}

// Handle surface requests
impl Dispatch<WlSurface, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlSurface,
        request: wl_surface::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Attach { buffer, x, y } => {
                tracing::info!("Surface attach: buffer={:?}, x={}, y={}", buffer, x, y);
            }
            wl_surface::Request::Commit => {
                tracing::info!("Surface commit");
            }
            _ => {
                tracing::debug!("Surface request: {:?}", request);
            }
        }
    }
}

// GlobalDispatch remains the same...
```

### Alternatives

#### Option 1: Using Smithay (mwm's way)

```rust
use smithay::wayland::compositor::CompositorState;

let compositor_state = CompositorState::new::<State>(&display_handle);

impl CompositorHandler for State {
    fn commit(&mut self, surface: &WlSurface) {
        // Handle surface commit
    }
}
```

**Pros:**
- Very simple
- Handles all protocol details
- Well-tested

**Cons:**
- Requires Smithay
- Less control

#### Option 2: Minimal Implementation (No Tracking)

If you don't need to track surfaces, you can skip the HashSet:

```rust
wl_compositor::Request::CreateSurface { id } => {
    let _surface = data_init.init(id, ());
    tracing::info!("Surface created");
}
```

**Pros:**
- Simpler
- Less memory

**Cons:**
- Can't iterate over surfaces
- Harder to debug
- Can't clean up properly

### Research Areas

**Learn about:**
- **Surface Lifecycle**: Create → Attach → Commit → Destroy
- **Buffers**: How pixel data is shared between client and compositor
- **Damage Tracking**: Efficient rendering by only updating changed regions
- **Surface States**: Pending vs current state (double-buffering)
- **Buffer Transforms**: Rotation, flipping, scaling

**Resources:**
- [Wayland Protocol: wl_surface](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_surface)
- [Wayland Book: Surfaces](https://wayland-book.com/surfaces/)
- [wayland-server WlSurface documentation](https://docs.rs/wayland-server/latest/wayland_server/protocol/wl_surface/)
- Search: "wayland surface attach commit rust"
- Search: "wayland-server create surface resource rust"

**What to research:**
- How does surface double-buffering work?
- What is the difference between surface damage and buffer damage?
- How do you render a surface to the screen?
- What happens when a surface is destroyed?

---

## Step 5: Registering wl_seat

### What is wl_seat?

`wl_seat` is for **input devices** - it's how clients get keyboard, mouse, touch, and tablet input.

**Think of a seat as a group of input devices:**
- **Seat** = A collection of input devices (keyboard, mouse, touchpad, etc.)
- **Keyboard** = For typing, key presses
- **Pointer** = For mouse/trackpad movement and clicks
- **Touch** = For touchscreen input
- **Tablet** = For graphics tablets

**What it provides:**
- `get_pointer` - Client requests pointer (mouse) input
- `get_keyboard` - Client requests keyboard input
- `get_touch` - Client requests touch input
- `capabilities` - Tells clients what input devices are available

**Why it's important:**
- Without it, clients can't receive keyboard/mouse input
- Users can't interact with windows
- No way to type, click, or navigate

**With wl_seat:**
- Clients can request input devices
- They receive keyboard/mouse events
- Users can interact with applications

### How mwm Does It (Smithay)

mwm uses Smithay's `SeatState`:

```rust
// mwm/src/main.rs
let mut seat_state = SeatState::<state::State>::new();

// Create a seat
let mut seat: Seat<state::State> = seat_state.new_wl_seat(&dh, "mwm_seat");
seat.add_keyboard(Default::default(), 500, 500)?;
seat.add_pointer();
```

**What's happening:**
- `SeatState::new()`: Creates the seat state manager
- `seat_state.new_wl_seat()`: Creates and registers the `wl_seat` global
- `seat.add_keyboard()`: Adds a keyboard device to the seat
- `seat.add_pointer()`: Adds a pointer (mouse) device to the seat

**What Smithay does automatically:**
- Registers the `wl_seat` global
- Handles `get_pointer`, `get_keyboard`, `get_touch` requests
- Manages input device state
- Provides event handling infrastructure

**Using Smithay (Option B - Recommended):**

```rust
use smithay::input::{SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

// In main(), after creating display handle:
let mut seat_state = SeatState::<State>::new();
let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
seat.add_keyboard(Default::default(), 500, 500)?;
seat.add_pointer();

// Store in State:
struct State {
    seat_state: SeatState<Self>,
    // ...
}

// Implement SeatHandler:
impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &smithay::input::Seat<Self>, _: CursorImageStatus) {
        // Handle cursor changes
    }

    fn focus_changed(&mut self, _: &smithay::input::Seat<Self>, _: Option<&WlSurface>) {}
}

delegate_seat!(State);
```

**That's it!** The `wl_seat` global is automatically registered. Much simpler!

**Pros:**
- Very simple - just create seat and add devices
- Handles all protocol details
- Well-tested input handling

**Cons:**
- Requires Smithay
- Less control over input handling
- Harder to understand what's happening

### Our Approach (wayland-server Directly - Option A)

With `wayland-server` directly, we need to:
1. Import `WlSeat` protocol types
2. Implement `Dispatch` for `WlSeat` to handle requests
3. Implement `GlobalDispatch` for `WlSeat`
4. Register the global with the display

**Note:** For now, we'll just register the global and handle the requests. Actual input handling (keyboard events, pointer movement) requires backend integration (libinput, etc.) which we'll cover later.

### Step 5.1: Import WlSeat Types

Add the imports for seat and input protocols:

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    protocol::wl_surface::{self, WlSurface},
    protocol::wl_seat::{self, WlSeat},
    protocol::wl_pointer::{self, WlPointer},
    protocol::wl_keyboard::{self, WlKeyboard},
    protocol::wl_touch::{self, WlTouch},
    Dispatch, GlobalDispatch, Resource,
};
```

**What each import does:**
- `WlSeat`: The server-side seat object type
- `wl_seat`: The protocol module (for Request enum, etc.)
- `WlPointer`, `WlKeyboard`, `WlTouch`: Input device types (needed for Dispatch implementations)
- `Resource`: Trait for getting object IDs
- We'll use these to create and handle seat and input requests

### Step 5.2: Implement Dispatch for WlSeat

The `Dispatch` trait handles seat requests. For `wl_seat`, you need to handle:
- `get_pointer` - Client wants pointer input
- `get_keyboard` - Client wants keyboard input
- `get_touch` - Client wants touch input

```rust
impl Dispatch<WlSeat, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlSeat,
        request: wl_seat::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetPointer { id } => {
                tracing::info!("Client requested pointer input");
                // TODO: Create pointer object
                // For now, we'll just acknowledge
                let _pointer = data_init.init(id, ());
            }
            wl_seat::Request::GetKeyboard { id } => {
                tracing::info!("Client requested keyboard input");
                // TODO: Create keyboard object
                // For now, we'll just acknowledge
                let _keyboard = data_init.init(id, ());
            }
            wl_seat::Request::GetTouch { id } => {
                tracing::info!("Client requested touch input");
                // TODO: Create touch object
                // For now, we'll just acknowledge
                let _touch = data_init.init(id, ());
            }
            _ => {
                tracing::debug!("Unhandled seat request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `GetPointer { id }`: Client wants pointer input, provides an `id` for the pointer object
- `GetKeyboard { id }`: Client wants keyboard input, provides an `id` for the keyboard object
- `GetTouch { id }`: Client wants touch input, provides an `id` for the touch object
- For now, we just create the objects - actual input events come later

**Important:** When we create these objects with `data_init.init()`, we need to have `Dispatch` implementations for `WlPointer`, `WlKeyboard`, and `WlTouch`. We'll add those in the next step.

### Step 5.3: Implement GlobalDispatch for WlSeat

Handle when clients bind to the seat global:

```rust
impl GlobalDispatch<WlSeat, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlSeat>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_seat");
        // Initialize the resource - this is REQUIRED!
        // Without this, you'll get: "Bind callback for interface wl_seat did not init new instance"
        let _seat = data_init.init(resource, ());
        tracing::debug!("WlSeat resource initialized");
    }
}
```

**What's happening:**
- `GlobalDispatch<WlSeat, ()>`: Handle when clients bind to `WlSeat` global
- `bind()`: Called when a client requests the seat global
- **IMPORTANT:** You MUST call `data_init.init(resource, ())` to initialize the resource
- Without this, you'll get: "Bind callback for interface wl_seat did not init new instance"
- The resource is created by calling `data_init.init()` - this is required!

### Step 5.4: Register the Global

Now register it with the display:

```rust
// After creating the display handle and registering wl_compositor
display_handle.create_global::<CompositorState, WlSeat, _>(7, ());
// Note: Version 7 is standard for wl_seat
```

**What's happening:**
- `create_global()`: Creates and registers the `wl_seat` global
- `7`: The protocol version (7 is standard for wl_seat)
- `()`: User data (we'll use this later)

**Where to put this:**
- After creating the display handle
- After registering `wl_compositor`
- Before starting the event loop

### Step 5.5: Implement Dispatch for Input Objects

**Important:** Before we can create `wl_pointer`, `wl_keyboard`, and `wl_touch` objects, we need to implement `Dispatch` for them. Otherwise, `data_init.init()` will fail because it requires these implementations.

Add these minimal implementations:

```rust
use wayland_server::{
    protocol::wl_pointer::{self, WlPointer},
    protocol::wl_keyboard::{self, WlKeyboard},
    protocol::wl_touch::{self, WlTouch},
    // ... other imports
};

// Handle pointer requests (minimal implementation for now)
impl Dispatch<WlPointer, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlPointer,
        request: wl_pointer::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Pointer request: {:?}", request);
        // TODO: Handle pointer requests (set_cursor, release, etc.)
    }
}

// Handle keyboard requests (minimal implementation for now)
impl Dispatch<WlKeyboard, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlKeyboard,
        request: wl_keyboard::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Keyboard request: {:?}", request);
        // TODO: Handle keyboard requests (release, etc.)
    }
}

// Handle touch requests (minimal implementation for now)
impl Dispatch<WlTouch, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlTouch,
        request: wl_touch::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Touch request: {:?}", request);
        // TODO: Handle touch requests (release, etc.)
    }
}
```

**What's happening:**
- These are minimal implementations that just log requests
- They're required for `data_init.init()` to work
- We'll add proper handling later when we implement input events
- For now, they just acknowledge that the objects exist

**Why we need them:**
- `data_init.init()` requires `Dispatch<I, U>` to be implemented for your state
- Without these, you'll get compilation errors when trying to create pointer/keyboard/touch objects
- They're placeholders for now - actual input handling comes later

### Complete Example

```rust
use wayland_server::{
    protocol::wl_compositor::{self, WlCompositor},
    protocol::wl_surface::{self, WlSurface},
    protocol::wl_seat::{self, WlSeat},
    protocol::wl_pointer::{self, WlPointer},
    protocol::wl_keyboard::{self, WlKeyboard},
    protocol::wl_touch::{self, WlTouch},
    Dispatch, GlobalDispatch, Resource,
};

// Handle seat requests
impl Dispatch<WlSeat, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlSeat,
        request: wl_seat::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetPointer { id } => {
                tracing::info!("Client requested pointer input");
                let _pointer = data_init.init(id, ());
            }
            wl_seat::Request::GetKeyboard { id } => {
                tracing::info!("Client requested keyboard input");
                let _keyboard = data_init.init(id, ());
            }
            wl_seat::Request::GetTouch { id } => {
                tracing::info!("Client requested touch input");
                let _touch = data_init.init(id, ());
            }
            _ => {}
        }
    }
}

// Handle when clients bind to the seat global
impl GlobalDispatch<WlSeat, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlSeat>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_seat");
        // Initialize the resource - this is REQUIRED!
        // Without this, you'll get: "Bind callback for interface wl_seat did not init new instance"
        let _seat = data_init.init(resource, ());
        tracing::debug!("WlSeat resource initialized");
    }
}

// Handle pointer requests
impl Dispatch<WlPointer, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlPointer,
        request: wl_pointer::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Pointer request: {:?}", request);
    }
}

// Handle keyboard requests
impl Dispatch<WlKeyboard, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlKeyboard,
        request: wl_keyboard::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Keyboard request: {:?}", request);
    }
}

// Handle touch requests
impl Dispatch<WlTouch, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlTouch,
        request: wl_touch::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::debug!("Touch request: {:?}", request);
    }
}

// In main(), after registering wl_compositor:
display_handle.create_global::<CompositorState, WlSeat, _>(7, ());
```

### What's Next?

**What we've accomplished:**
- ✅ Registered `wl_seat` global
- ✅ Implemented `Dispatch` for `WlSeat` to handle requests
- ✅ Implemented `Dispatch` for `WlPointer`, `WlKeyboard`, `WlTouch` (minimal)
- ✅ Clients can bind to `wl_seat` and request input devices
- ✅ Input objects are created successfully

**What's still missing:**
- ❌ We haven't connected to actual input devices (libinput, etc.)
- ❌ We can't send input events to clients yet
- ❌ Input objects exist but are "dumb" (no event handling)

**These will come later:**
- Backend integration for input devices (libinput, evdev, etc.)
- Sending keyboard/pointer/touch events to clients
- Handling input focus and cursor management
- Proper input event routing

**For now:**
- Clients can bind to `wl_seat` ✅
- They can request pointer/keyboard/touch objects ✅
- The objects are created ✅
- But they won't receive any input events yet (requires backend integration)

### Alternatives

#### Option 1: Using Smithay (mwm's way)

```rust
use smithay::wayland::seat::SeatState;

let mut seat_state = SeatState::<State>::new();
let mut seat = seat_state.new_wl_seat(&display_handle, "my_seat");
seat.add_keyboard(Default::default(), 500, 500)?;
seat.add_pointer();
```

**Pros:**
- Very simple
- Handles all protocol details
- Well-tested
- Includes input device integration

**Cons:**
- Requires Smithay
- Less control

#### Option 2: Multiple Seats

You can create multiple seats (e.g., for different users or input groups):

```rust
// Create multiple seats
display_handle.create_global::<CompositorState, WlSeat, _>(7, ());
display_handle.create_global::<CompositorState, WlSeat, _>(7, ());
```

**Pros:**
- Support multiple input groups
- Useful for multi-user scenarios

**Cons:**
- Usually not needed
- More complex to manage

### Research Areas

**Learn about:**
- **Input Devices**: How keyboards, mice, touchscreens work in Wayland
- **Input Events**: Key presses, pointer movement, touch events
- **Seat Capabilities**: How to advertise what input devices you have
- **Backend Integration**: libinput, evdev, etc.

**Resources:**
- [Wayland Protocol: wl_seat](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_seat)
- [Wayland Protocol: wl_pointer](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_pointer)
- [Wayland Protocol: wl_keyboard](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_keyboard)
- [wayland-server WlSeat documentation](https://docs.rs/wayland-server/latest/wayland_server/protocol/wl_seat/)
- Search: "wayland seat input rust"
- Search: "wayland-server wl_seat example"

**What to research:**
- How do input events flow from hardware to clients?
- What is the difference between pointer and touch input?
- How do you send keyboard events to clients?
- What backend libraries are used for input?

---

## Step 6: Registering wl_output

### What is wl_output?

`wl_output` represents a **display** or **screen** - it tells clients about your physical monitors, their sizes, refresh rates, and other properties.

**Think of outputs as physical displays:**
- **Output** = A physical monitor/screen
- **Mode** = Resolution and refresh rate (e.g., 1920x1080 @ 60Hz)
- **Geometry** = Position and size of the output
- **Scale** = DPI scaling factor (for HiDPI displays)

**What it provides:**
- `geometry` event - Tells clients the output's position and size
- `mode` event - Tells clients available resolutions/refresh rates
- `done` event - Signals that all output info has been sent
- `scale` event - Tells clients the DPI scale factor

**Why it's important:**
- Clients need to know where to render windows
- They need to know screen size for proper layout
- They need refresh rate info for smooth animations
- They need scale info for HiDPI displays

**Without wl_output:**
- Clients don't know about your displays
- They can't position windows correctly
- They can't optimize for screen size/resolution

**With wl_output:**
- Clients know about all your displays
- They can position windows correctly
- They can optimize rendering for each display

### How mwm Does It (Smithay)

mwm uses Smithay's `OutputManagerState` and `Output`:

```rust
// mwm/src/main.rs
let output_manager_state = OutputManagerState::new_with_xdg_output::<state::State>(&dh);

// Create an output
let output = output::Output::new("winit".to_string(), physical_properties);
output.create_global::<state::State>(&data.display.handle());

// Set output properties
let mode = output::Mode {
    size: (width, height),
    refresh: 60_000, // millihertz
};
output.change_current_state(Some(mode), None, None, Some(1));
output.set_preferred(mode);
```

**What's happening:**
- `OutputManagerState`: Manages output globals
- `Output::new()`: Creates a new output with a name
- `output.create_global()`: Registers the `wl_output` global
- `change_current_state()`: Sets the output's current mode, position, scale
- `set_preferred()`: Sets the preferred mode

**What Smithay does automatically:**
- Registers the `wl_output` global
- Sends geometry, mode, scale events to clients
- Manages output lifecycle
- Handles output state changes

**Using Smithay (Option B - Recommended):**

```rust
use smithay::output::{Output, OutputManagerState, PhysicalProperties, Mode};
use smithay::utils::Transform;

// In main(), after creating display handle:
let output_manager_state = OutputManagerState::new_with_xdg_output::<State>(&dh);

// Create an output (when you have display hardware info)
let output = Output::new("winit".to_string(), PhysicalProperties {
    size: (0, 0).into(),
    subpixel: Subpixel::Unknown,
    make: "mattland".into(),
    model: "Winit".into(),
});

// Register the output global
output.create_global::<State>(&dh);

// Set output mode
let mode = Mode {
    size: (1920, 1080).into(),
    refresh: 60_000, // millihertz
};
output.change_current_state(Some(mode), Some(Transform::Normal), None, Some((0, 0).into()));
output.set_preferred(mode);

// Store in State (if needed):
struct State {
    output_manager_state: OutputManagerState,
    // ...
}

// Implement OutputHandler (if using delegate_output):
// delegate_output!(State);
```

**Note:** In smithay 0.7.0, `OutputHandler` might have different requirements. You may need to check the API or skip outputs for now if you encounter issues.

**Pros:**
- Very simple - just create output and set properties
- Handles all protocol details
- Well-tested

**Cons:**
- Requires Smithay
- Less control over output management
- Harder to understand what's happening
- API differences between smithay versions

### Our Approach (wayland-server Directly - Option A)

With `wayland-server` directly, we need to:
1. Import `WlOutput` protocol types
2. Implement `Dispatch` for `WlOutput` (usually minimal - outputs are mostly one-way)
3. Implement `GlobalDispatch` for `WlOutput`
4. Register the global with the display
5. Send output events to clients (geometry, mode, done, scale)

**Note:** `wl_output` is mostly **one-way** - the compositor sends events to clients, clients rarely send requests. Most of the work is in sending events, not handling requests.

### Step 6.1: Import WlOutput Types

Add the import for output protocol:

```rust
use wayland_server::{
    protocol::wl_output::{self, WlOutput},
    // ... other imports
};
```

**What each import does:**
- `WlOutput`: The server-side output object type
- `wl_output`: The protocol module (for Event enum, etc.)
- We'll use these to create and manage outputs

### Step 6.2: Implement Dispatch for WlOutput

`wl_output` has very few client requests (usually just `release`). Most interaction is the compositor sending events to clients:

```rust
impl Dispatch<WlOutput, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlOutput,
        request: wl_output::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_output::Request::Release => {
                tracing::info!("Client released output");
                // Client is done with this output
            }
            _ => {
                tracing::debug!("Unhandled output request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `Release`: Client is done with the output (cleanup)
- Most of the work is sending events, not handling requests

### Step 6.3: Implement GlobalDispatch for WlOutput

Handle when clients bind to the output global:

```rust
impl GlobalDispatch<WlOutput, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlOutput>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_output");
        
        // Create the output resource
        let output = data_init.init(resource, ());
        
        // TODO: Send output events (geometry, mode, done, scale)
        // We'll implement this in the next step
    }
}
```

**What's happening:**
- `GlobalDispatch<WlOutput, ()>`: Handle when clients bind to `WlOutput` global
- `bind()`: Called when a client requests the output global
- We create the output resource
- We'll send output information in the next step

### Step 6.4: Register the Global

Now register it with the display:

```rust
// After creating the display handle and registering other globals
display_handle.create_global::<CompositorState, WlOutput, _>(4, ());
// Note: Version 4 is standard for wl_output
```

**What's happening:**
- `create_global()`: Creates and registers the `wl_output` global
- `4`: The protocol version (4 is standard for wl_output)
- `()`: User data (we'll use this later)

**Where to put this:**
- After creating the display handle
- After registering `wl_compositor` and `wl_seat`
- Before starting the event loop

### Step 6.5: Send Output Events (Basic)

When a client binds to an output, you should send them information about the output. For now, we'll send minimal information:

```rust
impl GlobalDispatch<WlOutput, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlOutput>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_output");
        
        // Create the output resource
        let output = data_init.init(resource, ());
        
        // Send basic output information
        // Geometry: x=0, y=0, physical_width=1920mm, physical_height=1080mm
        // Subpixel: Unknown
        // Make: "Unknown"
        // Model: "Unknown"
        output.geometry(
            0, 0,                    // x, y position
            1920, 1080,              // physical width, height (mm)
            wl_output::Subpixel::Unknown,
            "Unknown".into(),        // make
            "Unknown".into(),        // model
            wl_output::Transform::Normal,
        );
        
        // Send mode: 1920x1080 @ 60Hz, current and preferred
        output.mode(
            wl_output::Mode::Current | wl_output::Mode::Preferred,
            1920,                    // width
            1080,                    // height
            60000,                   // refresh rate (millihertz)
        );
        
        // Send scale factor (1 = normal, 2 = HiDPI)
        output.scale(1);
        
        // Signal that all output info has been sent
        output.done();
        
        tracing::debug!("Output information sent to client");
    }
}
```

**What each event does:**
- `geometry()`: Tells client the output's position and physical size
- `mode()`: Tells client available resolution and refresh rate
- `scale()`: Tells client the DPI scale factor
- `done()`: Signals that all output info has been sent

**For now:**
- We use hardcoded values (1920x1080 @ 60Hz)
- Later, we'll get this from actual display hardware
- This is enough for clients to work

### Complete Example

```rust
use wayland_server::{
    protocol::wl_output::{self, WlOutput},
    Dispatch, GlobalDispatch,
};

// Handle output requests
impl Dispatch<WlOutput, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlOutput,
        request: wl_output::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_output::Request::Release => {
                tracing::info!("Client released output");
            }
            _ => {}
        }
    }
}

// Handle when clients bind to the output global
impl GlobalDispatch<WlOutput, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlOutput>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_output");
        
        let output = data_init.init(resource, ());
        
        // Send output information
        output.geometry(
            0, 0,
            1920, 1080,
            wl_output::Subpixel::Unknown,
            "Unknown".into(),
            "Unknown".into(),
            wl_output::Transform::Normal,
        );
        output.mode(
            wl_output::Mode::Current | wl_output::Mode::Preferred,
            1920, 1080, 60000,
        );
        output.scale(1);
        output.done();
    }
}

// In main(), after registering other globals:
display_handle.create_global::<CompositorState, WlOutput, _>(4, ());
```

### What's Next?

**What we've accomplished:**
- ✅ Registered `wl_output` global
- ✅ Implemented `Dispatch` for `WlOutput`
- ✅ Implemented `GlobalDispatch` for `WlOutput`
- ✅ Send basic output information to clients

**What's still missing:**
- ❌ We're using hardcoded output values
- ❌ We haven't connected to actual display hardware
- ❌ We can't detect multiple displays
- ❌ We can't handle display changes (hotplug, etc.)

**These will come later:**
- Backend integration for display detection (DRM, X11, etc.)
- Dynamic output management
- Multiple display support
- Display hotplug handling

**For now:**
- Clients can bind to `wl_output` ✅
- They receive basic output information ✅
- They know about a single 1920x1080 display ✅
- But it's not connected to real hardware yet

### Alternatives

#### Option 1: Using Smithay (mwm's way)

```rust
use smithay::output::{Output, OutputManagerState};

let output_manager_state = OutputManagerState::new_with_xdg_output::<State>(&display_handle);
let output = Output::new("display".to_string(), physical_properties);
output.create_global::<State>(&display_handle);
output.change_current_state(Some(mode), None, None, Some(1));
```

**Pros:**
- Very simple
- Handles all protocol details
- Well-tested
- Includes display backend integration

**Cons:**
- Requires Smithay
- Less control

#### Option 2: Multiple Outputs

You can create multiple outputs for multiple displays:

```rust
// Create multiple outputs
display_handle.create_global::<CompositorState, WlOutput, _>(4, ());
display_handle.create_global::<CompositorState, WlOutput, _>(4, ());
```

**Pros:**
- Support multiple displays
- Useful for multi-monitor setups

**Cons:**
- Need to track which output is which
- More complex to manage

### Research Areas

**Learn about:**
- **Display Hardware**: How to detect and query displays
- **Output Modes**: Resolution, refresh rate, color depth
- **Output Geometry**: Position, size, rotation
- **DPI Scaling**: HiDPI displays and scale factors
- **Backend Integration**: DRM, X11, winit for display access

**Resources:**
- [Wayland Protocol: wl_output](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_output)
- [wayland-server WlOutput documentation](https://docs.rs/wayland-server/latest/wayland_server/protocol/wl_output/)
- Search: "wayland output display rust"
- Search: "wayland-server wl_output example"
- Search: "wayland compositor detect displays"

**What to research:**
- How do you detect connected displays?
- What is the difference between physical and logical size?
- How do you handle display hotplug?
- What backend libraries are used for display access?

---

## Step 7: Registering wl_shm

### What is wl_shm?

`wl_shm` (Shared Memory) is how clients share **pixel data** with your compositor. It's essential for rendering - without it, clients can't send you the actual image data to display.

**Think of shared memory as a mailbox:**
- **Shared Memory** = A piece of memory both client and compositor can access
- **Buffer** = The actual pixel data (RGBA pixels, etc.)
- **Pool** = A collection of buffers

**What it provides:**
- `create_pool` - Client creates a memory pool for buffers
- `format` event - Tells clients what pixel formats you support (ARGB8888, XRGB8888, etc.)

**Why it's essential:**
- Clients need to send pixel data to display windows
- Without it, surfaces can't have content
- It's the most common way to share buffers (simple and efficient)

**Without wl_shm:**
- Clients can create surfaces but can't attach buffers
- Windows appear but are blank/transparent
- No way to display actual content

**With wl_shm:**
- Clients can create buffers with pixel data
- They can attach buffers to surfaces
- Windows can display actual content

### How mwm Does It (Smithay)

mwm uses Smithay's `ShmState`:

```rust
// mwm/src/main.rs
let shm_state = ShmState::new::<state::State>(&dh, vec![]);
```

**That's it!** Smithay handles:
- Creating the global
- Registering it with the display
- Managing shared memory pools
- Handling buffer creation
- Format negotiation

**What ShmState does:**
- Automatically registers `wl_shm` global
- Handles `create_pool` requests
- Manages shared memory file descriptors
- Provides helpers for buffer operations

**Using Smithay (Option B - Recommended):**

```rust
use smithay::wayland::shm::{ShmHandler, ShmState};

// In main(), after creating display handle:
let shm_state = ShmState::new::<State>(&dh, vec![]);

// Store in State:
struct State {
    shm_state: ShmState,
    // ...
}

// Implement ShmHandler:
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_shm!(State);
```

**That's it!** The `wl_shm` global is automatically registered. Much simpler!

**Pros:**
- Very simple - just create the state object
- Handles all protocol details
- Well-tested

**Cons:**
- Requires Smithay
- Less control over memory management
- Harder to understand what's happening

### Our Approach (wayland-server Directly - Option A)

With `wayland-server` directly, we need to:
1. Import `WlShm` protocol types
2. Implement `Dispatch` for `WlShm` to handle requests
3. Implement `GlobalDispatch` for `WlShm`
4. Register the global with the display
5. Send format events to clients

**Note:** `wl_shm` is relatively simple - most of the work is in handling `create_pool` requests and managing the shared memory file descriptors.

### Step 7.1: Import WlShm Types

Add the import for shm protocol:

```rust
use wayland_server::{
    protocol::wl_shm::{self, WlShm},
    // ... other imports
};
```

**What each import does:**
- `WlShm`: The server-side shm object type
- `wl_shm`: The protocol module (for Request enum, Format enum, etc.)
- We'll use these to create and handle shm requests

### Step 7.2: Implement Dispatch for WlShm

The `Dispatch` trait handles shm requests. For `wl_shm`, you need to handle:
- `create_pool` - Client wants to create a memory pool

```rust
impl Dispatch<WlShm, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlShm,
        request: wl_shm::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_shm::Request::CreatePool { id, fd, size } => {
                tracing::info!("Client requested to create a shared memory pool (size: {})", size);
                // TODO: Create pool object
                // For now, we'll just acknowledge
                let _pool = data_init.init(id, ());
                // Note: We should keep track of the fd, but for now we'll just create the pool
            }
            _ => {
                tracing::debug!("Unhandled shm request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `CreatePool { id, fd, size }`: Client wants to create a memory pool
  - `id`: Object ID for the new pool
  - `fd`: File descriptor for the shared memory
  - `size`: Size of the shared memory in bytes
- For now, we just create the pool object - proper memory management comes later

**Note:** We're creating `wl_shm_pool` objects, but we'll need to implement `Dispatch` for those too (in later steps).

### Step 7.3: Implement GlobalDispatch for WlShm

Handle when clients bind to the shm global:

```rust
impl GlobalDispatch<WlShm, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlShm>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_shm");
        
        // Create the shm resource
        let shm = data_init.init(resource, ());
        
        // Send format events - tell client what pixel formats we support
        // ARGB8888: Alpha, Red, Green, Blue, 8 bits each
        shm.format(wl_shm::Format::Argb8888);
        // XRGB8888: X (unused), Red, Green, Blue, 8 bits each
        shm.format(wl_shm::Format::Xrgb8888);
        
        tracing::debug!("Format events sent to client");
    }
}
```

**What's happening:**
- `GlobalDispatch<WlShm, ()>`: Handle when clients bind to `WlShm` global
- `bind()`: Called when a client requests the shm global
- We create the shm resource
- We send `format` events to tell clients what pixel formats we support
- Common formats: `Argb8888` (with alpha), `Xrgb8888` (no alpha)

**Why send formats:**
- Clients need to know what pixel formats you support
- They'll create buffers in one of these formats
- Without format events, clients don't know what to use

### Step 7.4: Register the Global

Now register it with the display:

```rust
// After creating the display handle and registering other globals
display_handle.create_global::<CompositorState, WlShm, _>(1, ());
// Note: Version 1 is standard for wl_shm
```

**What's happening:**
- `create_global()`: Creates and registers the `wl_shm` global
- `1`: The protocol version (1 is standard for wl_shm)
- `()`: User data (we'll use this later)

**Where to put this:**
- After creating the display handle
- After registering `wl_compositor`, `wl_seat`, and `wl_output`
- Before starting the event loop

### Step 7.5: Implement Dispatch for WlShmPool (Required)

**Important:** When we create `wl_shm_pool` objects, we need to implement `Dispatch` for them. Otherwise, `data_init.init()` will fail.

Add this minimal implementation:

```rust
use wayland_server::protocol::wl_shm_pool::{self, WlShmPool};

// Handle pool requests (minimal implementation for now)
impl Dispatch<WlShmPool, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlShmPool,
        request: wl_shm_pool::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => {
                tracing::info!("Client requested to create buffer: {}x{} (offset: {}, stride: {})", 
                    width, height, offset, stride);
                // TODO: Create buffer object
                let _buffer = data_init.init(id, ());
            }
            wl_shm_pool::Request::Destroy => {
                tracing::info!("Client destroyed shared memory pool");
                // TODO: Clean up pool resources
            }
            wl_shm_pool::Request::Resize { size } => {
                tracing::debug!("Client resized pool to {} bytes", size);
                // TODO: Handle pool resize
            }
            _ => {
                tracing::debug!("Unhandled pool request: {:?}", request);
            }
        }
    }
}
```

**What each request does:**
- `CreateBuffer`: Client wants to create a buffer from the pool
- `Destroy`: Client is done with the pool (cleanup)
- `Resize`: Client wants to resize the pool

**For now:**
- We just log these requests
- We'll implement proper handling in later steps
- The important thing is that pools and buffers are being created!

### Complete Example

```rust
use wayland_server::{
    protocol::wl_shm::{self, WlShm},
    protocol::wl_shm_pool::{self, WlShmPool},
    Dispatch, GlobalDispatch,
};

// Handle shm requests
impl Dispatch<WlShm, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlShm,
        request: wl_shm::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_shm::Request::CreatePool { id, fd, size } => {
                tracing::info!("Client requested to create pool (size: {})", size);
                let _pool = data_init.init(id, ());
                // Note: fd is the shared memory file descriptor
            }
            _ => {}
        }
    }
}

// Handle when clients bind to the shm global
impl GlobalDispatch<WlShm, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlShm>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_shm");
        
        let shm = data_init.init(resource, ());
        
        // Send format events
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

// Handle pool requests
impl Dispatch<WlShmPool, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlShmPool,
        request: wl_shm_pool::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => {
                tracing::info!("Client requested buffer: {}x{}", width, height);
                let _buffer = data_init.init(id, ());
            }
            wl_shm_pool::Request::Destroy => {
                tracing::info!("Pool destroyed");
            }
            wl_shm_pool::Request::Resize { size } => {
                tracing::debug!("Pool resized to {}", size);
            }
            _ => {}
        }
    }
}

// In main(), after registering other globals:
display_handle.create_global::<CompositorState, WlShm, _>(1, ());
```

### What's Next?

**What we've accomplished:**
- ✅ Registered `wl_shm` global
- ✅ Implemented `Dispatch` for `WlShm` to handle requests
- ✅ Implemented `GlobalDispatch` for `WlShm`
- ✅ Implemented `Dispatch` for `WlShmPool` (required)
- ✅ Send format events to clients
- ✅ Clients can create pools and buffers

**What's still missing:**
- ❌ We haven't implemented `Dispatch` for `wl_buffer` yet
- ❌ We're not actually using the shared memory file descriptors
- ❌ We can't read pixel data from buffers yet

**These will come later:**
- Implementing buffer handling
- Reading pixel data from shared memory
- Using buffers for rendering
- Proper memory management

**For now:**
- Clients can bind to `wl_shm` ✅
- They can create pools and buffers ✅
- They can attach buffers to surfaces ✅
- But we can't read the pixel data yet (requires buffer implementation)

### Alternatives

#### Option 1: Using Smithay (mwm's way)

```rust
use smithay::wayland::shm::ShmState;

let shm_state = ShmState::new::<State>(&display_handle, vec![]);
// That's it! Global is registered automatically
```

**Pros:**
- Very simple
- Handles all protocol details
- Well-tested
- Includes buffer management

**Cons:**
- Requires Smithay
- Less control

#### Option 2: Custom Format Support

You can choose which formats to support:

```rust
// Only support XRGB8888 (no alpha)
shm.format(wl_shm::Format::Xrgb8888);

// Or support more formats
shm.format(wl_shm::Format::Argb8888);
shm.format(wl_shm::Format::Xrgb8888);
shm.format(wl_shm::Format::Rgb565);  // 16-bit color
```

**Pros:**
- Control over supported formats
- Can optimize for specific use cases

**Cons:**
- Clients might not support your formats
- Usually better to support common formats

### Research Areas

**Learn about:**
- **Shared Memory**: How memory is shared between processes
- **Pixel Formats**: ARGB8888, XRGB8888, RGB565, etc.
- **Buffer Management**: How to read pixel data from buffers
- **Memory Mapping**: mmap, file descriptors, etc.

**Resources:**
- [Wayland Protocol: wl_shm](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_shm)
- [Wayland Protocol: wl_shm_pool](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_shm_pool)
- [wayland-server WlShm documentation](https://docs.rs/wayland-server/latest/wayland_server/protocol/wl_shm/)
- Search: "wayland shared memory rust"
- Search: "wayland-server wl_shm example"
- Search: "wayland buffer pixel format"

**What to research:**
- How does shared memory work in Linux?
- What are the different pixel formats?
- How do you read pixel data from a buffer?
- What is stride and why is it important?

---

---

## Step 8: Registering xdg_wm_base

### What is xdg_wm_base?

`xdg_wm_base` (also called "XDG Shell") is the protocol that allows clients to create **proper desktop windows** with:
- **Window titles** - "Firefox", "Terminal", etc.
- **Window decorations** - borders, title bars, close buttons
- **Window management** - minimize, maximize, resize, move
- **Window types** - desktop, dock, tooltip, etc.
- **Positioning** - where windows appear on screen

**Without xdg_wm_base:**
- Clients can only create raw surfaces (no window management)
- No window titles or decorations
- No way to tell clients about window state changes
- Very basic compositor (like a framebuffer)

**With xdg_wm_base:**
- Clients can create proper windows
- You can manage windows (move, resize, minimize)
- Clients get feedback about window state
- Professional desktop environment!

### How mwm Does It (Smithay)

mwm uses Smithay's `XdgShellState`:

```rust
// mwm/src/main.rs
let xdg_shell_state = XdgShellState::new::<state::State>(&dh);

// mwm/src/state.rs
impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }
    
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // handle new window creation
    }
    
    fn new_popup(&mut self, surface: PopupSurface) {
        // handle popup creation
    }
    
    // ... other methods
}
```

**What's happening:**
- Smithay's `XdgShellState` automatically registers `xdg_wm_base` global
- Provides high-level types like `ToplevelSurface` and `PopupSurface`
- Handles protocol details automatically

**Using Smithay (Option B - Recommended):**

```rust
use smithay::wayland::shell::xdg::{XdgShellHandler, XdgShellState};

// In main(), after creating display handle:
let xdg_shell_state = XdgShellState::new::<State>(&dh);

// Store in State:
struct State {
    xdg_shell_state: XdgShellState,
    // ...
}

// Implement XdgShellHandler:
impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        tracing::info!("New window created");
        // Handle new window
    }

    fn toplevel_destroyed(&mut self, _: ToplevelSurface) {
        tracing::info!("Window destroyed");
        // Handle window destruction
    }

    fn new_popup(&mut self, _: PopupSurface, _: PositionerState) {
        // Handle popup
    }

    fn move_request(&mut self, _: ToplevelSurface, _: WlSeat, _: Serial) {
        // Handle move request
    }

    fn resize_request(&mut self, _: ToplevelSurface, _: WlSeat, _: Serial, _: ResizeEdge) {
        // Handle resize request
    }

    fn grab(&mut self, _: PopupSurface, _: WlSeat, _: Serial) {
        // Handle popup grab
    }

    fn reposition_request(&mut self, _: PopupSurface, _: PositionerState, _: u32) {
        // Handle popup reposition
    }
}

delegate_xdg_shell!(State);
```

**That's it!** The `xdg_wm_base` global is automatically registered. Much simpler than manual implementation!

**Pros:**
- Very easy - just create the state object
- High-level abstractions (ToplevelSurface, etc.)
- Handles all protocol complexity

**Cons:**
- Requires Smithay
- Less control over protocol details
- Harder to understand what's happening under the hood

### Our Approach (wayland-server Directly - Option A)

We'll use `wayland-protocols` to get the `xdg_wm_base` protocol types and implement the handlers manually.

**What we need to do:**
1. Import `xdg_wm_base` protocol types
2. Implement `GlobalDispatch<XdgWmBase>` for client binding
3. Implement `Dispatch<XdgWmBase>` for protocol requests
4. Implement `Dispatch<XdgSurface>` for surface management
5. Implement `Dispatch<XdgToplevel>` for window management
6. Register the global

**This is more complex** than previous globals because XDG Shell has multiple object types that interact with each other.

---

### Step 8.1: Import Protocol Types

Add the XDG protocol types to your imports:

```rust
// src/handlers.rs
use wayland_server::{
    // ... existing imports ...
    protocol::xdg::shell::server::{
        xdg_wm_base::{self, XdgWmBase},
        xdg_surface::{self, XdgSurface},
        xdg_toplevel::{self, XdgToplevel},
        xdg_popup::{self, XdgPopup},
    },
};
```

**What each type does:**
- `XdgWmBase` - The global object clients bind to
- `XdgSurface` - Wraps a `wl_surface` with XDG window management
- `XdgToplevel` - A top-level window (normal application window)
- `XdgPopup` - A popup window (menus, tooltips, etc.)

**Alternative: Using wayland-protocols-wlr**

If you want wlroots-specific XDG extensions:

```rust
use wayland_protocols_wlr::xdg::shell::server::xdg_wm_base::*;
```

**When to use:**
- If you're building a wlroots-based compositor
- Usually not needed for basic compositors

---

### Step 8.2: Implement GlobalDispatch for XdgWmBase

When a client binds to `xdg_wm_base`, we need to create the resource:

```rust
// src/handlers.rs
impl GlobalDispatch<XdgWmBase, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<XdgWmBase>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to xdg_wm_base");
        
        // create the xdg_wm_base resource
        let _wm_base = data_init.init(resource, ());
        
        // xdg_wm_base doesn't send any events on bind
        // clients will call get_xdg_surface() next
    }
}
```

**What's happening:**
- Client binds to `xdg_wm_base` global
- We create the `XdgWmBase` resource
- Client can now call methods on it

---

### Step 8.3: Implement Dispatch for XdgWmBase

Clients will call `get_xdg_surface()` to create XDG surfaces:

```rust
// src/handlers.rs
impl Dispatch<XdgWmBase, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &XdgWmBase,
        request: xdg_wm_base::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                tracing::info!("Client requested xdg_surface for surface {:?}", surface.id());
                
                // create the xdg_surface resource
                // note: surface is a wl_surface that the client already created
                let _xdg_surface = data_init.init(id, ());
                
                // TODO: track the xdg_surface in compositor state
            }
            xdg_wm_base::Request::Pong { serial: _ } => {
                // ping/pong is used to check if client is alive
                tracing::debug!("Client sent pong");
            }
            _ => {
                tracing::debug!("Unhandled xdg_wm_base request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- Client calls `get_xdg_surface(surface)` where `surface` is a `wl_surface`
- We create an `XdgSurface` that wraps the `wl_surface`
- The `XdgSurface` provides window management features

**Important:** The `surface` parameter is a `WlSurface` that the client already created via `wl_compositor.create_surface()`. We're just wrapping it with XDG functionality.

---

### Step 8.4: Implement Dispatch for XdgSurface

`XdgSurface` is the bridge between a raw `wl_surface` and window management. Clients can get a toplevel or popup from it:

```rust
// src/handlers.rs
impl Dispatch<XdgSurface, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &XdgSurface,
        request: xdg_surface::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            xdg_surface::Request::GetToplevel { id } => {
                tracing::info!("Client requested xdg_toplevel (window)");
                
                // create the toplevel resource
                let _toplevel = data_init.init(id, ());
                
                // TODO: track the toplevel in compositor state
                // TODO: send initial configure event
            }
            xdg_surface::Request::GetPopup { id, parent, positioner } => {
                tracing::info!("Client requested xdg_popup (popup menu)");
                
                // create the popup resource
                let _popup = data_init.init(id, ());
                
                // TODO: track the popup in compositor state
                // TODO: send initial configure event
            }
            xdg_surface::Request::SetWindowGeometry { x, y, width, height } => {
                tracing::debug!("Client set window geometry: {}x{} at ({}, {})", width, height, x, y);
                // TODO: store geometry
            }
            xdg_surface::Request::AckConfigure { serial: _ } => {
                tracing::debug!("Client acknowledged configure");
                // TODO: handle configure acknowledgment
            }
            _ => {
                tracing::debug!("Unhandled xdg_surface request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `GetToplevel` - Client wants a normal window (like a terminal or browser)
- `GetPopup` - Client wants a popup (like a context menu)
- `SetWindowGeometry` - Client tells us the window's geometry
- `AckConfigure` - Client acknowledges a configure event we sent

**Important:** When a client gets a toplevel, we should send a `configure` event to tell it the window size and state. We'll do this in the next step.

---

### Step 8.5: Implement Dispatch for XdgToplevel

`XdgToplevel` represents a top-level window. Clients can set titles, request states, etc.:

```rust
// src/handlers.rs
impl Dispatch<XdgToplevel, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        resource: &XdgToplevel,
        request: xdg_toplevel::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            xdg_toplevel::Request::SetParent { parent: _ } => {
                tracing::debug!("Client set window parent");
                // TODO: handle parent window
            }
            xdg_toplevel::Request::SetTitle { title } => {
                tracing::info!("Window title: {}", title);
                // TODO: store title
            }
            xdg_toplevel::Request::SetAppId { app_id } => {
                tracing::info!("Window app ID: {}", app_id);
                // TODO: store app ID
            }
            xdg_toplevel::Request::ShowWindowMenu { seat: _, serial: _, x, y } => {
                tracing::debug!("Client requested window menu at ({}, {})", x, y);
                // TODO: show window menu
            }
            xdg_toplevel::Request::Move { seat: _, serial: _ } => {
                tracing::info!("Client requested window move");
                // TODO: start window move
            }
            xdg_toplevel::Request::Resize { seat: _, serial: _, edges } => {
                tracing::info!("Client requested window resize (edges: {:?})", edges);
                // TODO: start window resize
            }
            xdg_toplevel::Request::SetMaxSize { width, height } => {
                tracing::debug!("Client set max size: {}x{}", width, height);
                // TODO: store max size
            }
            xdg_toplevel::Request::SetMinSize { width, height } => {
                tracing::debug!("Client set min size: {}x{}", width, height);
                // TODO: store min size
            }
            xdg_toplevel::Request::SetMaximized => {
                tracing::info!("Client requested maximize");
                // TODO: maximize window
            }
            xdg_toplevel::Request::UnsetMaximized => {
                tracing::info!("Client requested unmaximize");
                // TODO: unmaximize window
            }
            xdg_toplevel::Request::SetFullscreen { output: _ } => {
                tracing::info!("Client requested fullscreen");
                // TODO: fullscreen window
            }
            xdg_toplevel::Request::UnsetFullscreen => {
                tracing::info!("Client requested unfullscreen");
                // TODO: unfullscreen window
            }
            xdg_toplevel::Request::SetMinimized => {
                tracing::info!("Client requested minimize");
                // TODO: minimize window
            }
            _ => {
                tracing::debug!("Unhandled xdg_toplevel request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `SetTitle` - Client sets window title ("Firefox", "Terminal", etc.)
- `SetAppId` - Client sets application ID (for window matching, etc.)
- `Move` / `Resize` - Client requests interactive window operations
- `SetMaximized` / `SetFullscreen` / `SetMinimized` - Client requests window states

**Important:** When clients request states (maximize, fullscreen, etc.), we should send a `configure` event to confirm the state change. We'll implement this later when we add window management logic.

---

### Step 8.6: Implement Dispatch for XdgPopup (Optional)

Popups are simpler - they're just positioned windows:

```rust
// src/handlers.rs
impl Dispatch<XdgPopup, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &XdgPopup,
        request: xdg_popup::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            xdg_popup::Request::Grab { seat: _, serial: _ } => {
                tracing::debug!("Client requested popup grab");
                // TODO: handle popup grab
            }
            _ => {
                tracing::debug!("Unhandled xdg_popup request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `Grab` - Client wants to grab input for the popup (like a context menu)

---

### Step 8.7: Register the Global

Add the global registration in `main.rs`:

```rust
// src/main.rs
use wayland_server::{
    // ... existing imports ...
    protocol::xdg::shell::server::xdg_wm_base::XdgWmBase,
};

// In main(), after registering wl_shm:
display_handle.create_global::<CompositorState, XdgWmBase, _>(1, ());
tracing::debug!("xdg_wm_base global registered");
```

**Version:** XDG Shell version 1 is the stable version. Version 2+ adds more features but version 1 is sufficient for basic window management.

---

### Step 8.8: Send Configure Events (Basic)

When a client creates a toplevel, we should send a `configure` event to tell it the window size. For now, we'll send a simple configure:

```rust
// In Dispatch<XdgSurface> for GetToplevel:
xdg_surface::Request::GetToplevel { id } => {
    tracing::info!("Client requested xdg_toplevel (window)");
    
    let toplevel = data_init.init(id, ());
    
    // send initial configure event
    // configure tells client: "your window should be this size"
    // serial is used to match configure with ack_configure
    let serial = 1; // TODO: use proper serial from display
    toplevel.configure(1920, 1080, &[]); // width, height, states
    
    // also send configure to the xdg_surface
    // (we need to get the xdg_surface from somewhere - this is simplified)
    // xdg_surface.configure(serial);
}
```

**What's happening:**
- `toplevel.configure()` - Tells client the window size and states
- `xdg_surface.configure()` - Tells client to apply the configuration
- Client will call `ack_configure(serial)` when done

**Note:** This is simplified. In a real compositor, you'd:
- Track the relationship between `XdgSurface` and `XdgToplevel`
- Use proper serial numbers from the display
- Send configure events when window state changes (resize, maximize, etc.)

---

### Summary

After Step 8, your compositor can:
- ✅ Register `xdg_wm_base` global
- ✅ Handle client binding to XDG shell
- ✅ Create XDG surfaces from `wl_surface`
- ✅ Create toplevel windows and popups
- ✅ Receive window titles, app IDs, and state requests
- ✅ Send basic configure events

**What's next:**
- Track windows in `CompositorState`
- Implement proper configure event handling
- Add window management logic (move, resize, minimize, etc.)
- Render windows on screen

---

### Alternatives

**Alternative 1: Using Smithay's XdgShellState**

Instead of manual implementation:

```rust
use smithay::wayland::shell::xdg::XdgShellState;

let xdg_shell_state = XdgShellState::new::<CompositorState>(&display_handle);
```

**Pros:**
- Much simpler
- Handles all protocol details
- High-level types (ToplevelSurface, etc.)

**Cons:**
- Requires Smithay
- Less control

**Alternative 2: Using wlroots**

If you're using wlroots:

```rust
use wlroots::xdg_shell::XdgShell;
```

**When to use:**
- If you're building a wlroots-based compositor
- Provides full window management

---

### Research Areas

**Learn about:**
- **XDG Shell Protocol**: The full protocol specification
- **Window States**: Maximized, fullscreen, minimized, etc.
- **Configure Events**: How clients and compositors coordinate window size
- **Serial Numbers**: How to track configure/ack pairs
- **Window Management**: Moving, resizing, minimizing windows

**Resources:**
- [Wayland Protocol: xdg_wm_base](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-xdg_wm_base)
- [Wayland Protocol: xdg_surface](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-xdg_surface)
- [Wayland Protocol: xdg_toplevel](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-xdg_toplevel)
- [wayland-protocols XDG Shell](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/stable/xdg-shell/xdg-shell.xml)
- Search: "wayland xdg shell rust"
- Search: "wayland-server xdg_wm_base example"
- Search: "wayland configure event serial"

**What to research:**
- How do configure events work?
- What are serial numbers used for?
- How do you track window state?
- How do you implement window move/resize?
- What is the relationship between wl_surface and xdg_surface?

---

---

## Step 9: Registering wl_data_device_manager

### What is wl_data_device_manager?

`wl_data_device_manager` (often called "data device") is the protocol that enables **clipboard and selection** functionality:
- **Copy/Paste** - Transferring text/data between applications
- **Drag & Drop** - Dragging files, text, etc. between windows
- **Primary Selection** - Middle-click paste (X11-style)
- **Data Transfer** - Sharing data between clients

**Without wl_data_device_manager:**
- No clipboard support (Ctrl+C/Ctrl+V doesn't work)
- No drag & drop
- Applications can't share data
- Very limited desktop experience

**With wl_data_device_manager:**
- Full clipboard support
- Drag & drop works
- Applications can share data
- Professional desktop experience!

**Note:** The global is `wl_data_device_manager`, but clients create `wl_data_device` objects from it. Think of it like:
- `wl_data_device_manager` = The factory (global)
- `wl_data_device` = The actual device (created per seat)

### How mwm Does It (Smithay)

mwm uses Smithay's `DataDeviceState`:

```rust
// mwm/src/main.rs
let data_device_state = DataDeviceState::new::<state::State>(&dh);

// mwm/src/state.rs
impl DataDeviceHandler for State {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
    
    // ... other methods for handling data transfer
}
```

**What's happening:**
- Smithay's `DataDeviceState` automatically registers `wl_data_device_manager` global
- Handles all protocol details automatically
- Provides high-level abstractions for data transfer

**Using Smithay (Option B - Recommended):**

```rust
use smithay::wayland::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
};

// In main(), after creating display handle:
let data_device_state = DataDeviceState::new::<State>(&dh);

// Store in State:
struct State {
    data_device_state: DataDeviceState,
    // ...
}

// Implement handlers:
impl ClientDndGrabHandler for State {}
impl ServerDndGrabHandler for State {}

impl DataDeviceHandler for State {
    type SelectionUserData = ();

    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

delegate_data_device!(State);
```

**Note:** In smithay 0.7.0, the `data_device` module might be in a different location or have API differences. If you encounter import errors, you may need to check the smithay 0.7.0 documentation or use the git version like mwm does.

**That's it!** The `wl_data_device_manager` global is automatically registered. Much simpler!

**Pros:**
- Very easy - just create the state object
- Handles all protocol complexity
- Well-tested clipboard/drag-drop implementation

**Cons:**
- Requires Smithay
- Less control over protocol details
- API differences between smithay versions

### Our Approach (wayland-server Directly - Option A)

We'll use `wayland-protocols` to get the `wl_data_device_manager` protocol types and implement the handlers manually.

**What we need to do:**
1. Import `wl_data_device_manager` protocol types
2. Implement `GlobalDispatch<WlDataDeviceManager>` for client binding
3. Implement `Dispatch<WlDataDeviceManager>` for `create_data_source` and `get_data_device` requests
4. Implement `Dispatch<WlDataDevice>` for data device operations
5. Implement `Dispatch<WlDataSource>` for data source operations
6. Register the global

**This is moderately complex** because data transfer involves multiple objects working together.

---

### Step 9.1: Import Protocol Types

Add the data device protocol types to your imports:

```rust
// src/handlers.rs
use wayland_protocols::wayland::server::wl_data_device_manager::{self, WlDataDeviceManager};
use wayland_protocols::wayland::server::wl_data_device::{self, WlDataDevice};
use wayland_protocols::wayland::server::wl_data_source::{self, WlDataSource};
use wayland_protocols::wayland::server::wl_data_offer::{self, WlDataOffer};
```

**What each type does:**
- `WlDataDeviceManager` - The global object clients bind to
- `WlDataDevice` - Represents a data device (one per seat) for receiving data
- `WlDataSource` - Represents a data source (what's being copied/dragged)
- `WlDataOffer` - Represents an offer of data (what's available to paste)

**Alternative: Using wayland-protocols-wlr**

If you want wlroots-specific data device extensions:

```rust
use wayland_protocols_wlr::data_control::server::*;
```

**When to use:**
- If you're building a wlroots-based compositor
- Usually not needed for basic compositors

---

### Step 9.2: Implement GlobalDispatch for WlDataDeviceManager

When a client binds to `wl_data_device_manager`, we need to create the resource:

```rust
// src/handlers.rs
impl GlobalDispatch<WlDataDeviceManager, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &wayland_server::DisplayHandle,
        _client: &wayland_server::Client,
        resource: wayland_server::New<WlDataDeviceManager>,
        _global_data: &(),
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        tracing::info!("Client bound to wl_data_device_manager");
        
        // create the wl_data_device_manager resource
        let _manager = data_init.init(resource, ());
        
        // wl_data_device_manager doesn't send any events on bind
        // clients will call create_data_source() or get_data_device() next
    }
}
```

**What's happening:**
- Client binds to `wl_data_device_manager` global
- We create the `WlDataDeviceManager` resource
- Client can now call methods on it

---

### Step 9.3: Implement Dispatch for WlDataDeviceManager

Clients will call `create_data_source()` (for copying) or `get_data_device()` (for pasting):

```rust
// src/handlers.rs
impl Dispatch<WlDataDeviceManager, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                tracing::info!("Client requested to create data source (for copying)");
                
                // create the data source resource
                let _data_source = data_init.init(id, ());
                
                // TODO: track the data source in compositor state
            }
            wl_data_device_manager::Request::GetDataDevice { id, seat } => {
                tracing::info!("Client requested data device for seat {:?}", seat.id());
                
                // create the data device resource
                // note: seat is a wl_seat that the client already has
                let _data_device = data_init.init(id, ());
                
                // TODO: track the data device in compositor state
                // TODO: send selection event if there's a current selection
            }
            _ => {
                tracing::debug!("Unhandled wl_data_device_manager request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `CreateDataSource` - Client wants to create a data source (for copying/dragging)
- `GetDataDevice` - Client wants a data device (for pasting/receiving)
  - The `seat` parameter is a `WlSeat` that the client already has
  - Each seat can have its own data device

---

### Step 9.4: Implement Dispatch for WlDataSource

`WlDataSource` represents data being copied or dragged. Clients set MIME types and offer data:

```rust
// src/handlers.rs
impl Dispatch<WlDataSource, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlDataSource,
        request: wl_data_source::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_data_source::Request::Offer { mime_type } => {
                tracing::info!("Data source offers MIME type: {}", mime_type);
                // TODO: track available MIME types
            }
            wl_data_source::Request::Destroy => {
                tracing::info!("Client destroyed data source");
                // TODO: clean up data source
            }
            wl_data_source::Request::SetActions { dnd_actions } => {
                tracing::debug!("Data source set drag & drop actions: {:?}", dnd_actions);
                // TODO: track available actions (copy, move, etc.)
            }
            _ => {
                tracing::debug!("Unhandled wl_data_source request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `Offer` - Client offers a MIME type (e.g., "text/plain", "text/html")
- `SetActions` - Client sets available drag & drop actions (copy, move, etc.)
- `Destroy` - Client destroys the data source

**Important:** When a client sets a selection (Ctrl+C), we need to notify other clients via their data devices. We'll implement this later.

---

### Step 9.5: Implement Dispatch for WlDataDevice

`WlDataDevice` is what clients use to receive data (paste, drop). It receives selection and drop events:

```rust
// src/handlers.rs
impl Dispatch<WlDataDevice, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        resource: &WlDataDevice,
        request: wl_data_device::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device::Request::StartDrag {
                source,
                origin: _,
                icon: _,
                serial: _,
            } => {
                tracing::info!("Client started drag operation");
                // TODO: handle drag start
                // source is a WlDataSource
            }
            wl_data_device::Request::SetSelection { source, serial: _ } => {
                tracing::info!("Client set selection (clipboard)");
                // TODO: handle selection change
                // source is a WlDataSource (or None to clear)
                // TODO: notify other clients about new selection
            }
            wl_data_device::Request::Release => {
                tracing::info!("Client released data device");
                // TODO: clean up data device
            }
            _ => {
                tracing::debug!("Unhandled wl_data_device request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `StartDrag` - Client starts a drag operation
- `SetSelection` - Client sets the selection (clipboard) - this is called on Ctrl+C
- `Release` - Client releases the data device

**Important:** When a client calls `set_selection`, we need to:
1. Store the selection source
2. Send `selection` events to other clients' data devices
3. When another client requests data, we forward the request to the source

---

### Step 9.6: Implement Dispatch for WlDataOffer

`WlDataOffer` represents an offer of data. It's created by the compositor and sent to clients:

```rust
// src/handlers.rs
impl Dispatch<WlDataOffer, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        _client: &wayland_server::Client,
        _resource: &WlDataOffer,
        request: wl_data_offer::Request,
        _data: &(),
        _dhandle: &wayland_server::DisplayHandle,
        _data_init: &mut wayland_server::DataInit<'_, Self>,
    ) {
        match request {
            wl_data_offer::Request::Accept { mime_type: _ } => {
                tracing::debug!("Client accepted data offer");
                // TODO: handle accept
            }
            wl_data_offer::Request::Receive { mime_type, fd } => {
                tracing::info!("Client requested to receive data: {} (fd: {:?})", mime_type, fd);
                // TODO: forward data request to source
                // TODO: write data to fd
            }
            wl_data_offer::Request::Destroy => {
                tracing::info!("Client destroyed data offer");
                // TODO: clean up data offer
            }
            wl_data_offer::Request::Finish => {
                tracing::debug!("Client finished drag operation");
                // TODO: handle drag finish
            }
            wl_data_offer::Request::SetActions { preferred_action: _, accepted_action: _ } => {
                tracing::debug!("Client set drag actions");
                // TODO: handle action selection
            }
            _ => {
                tracing::debug!("Unhandled wl_data_offer request: {:?}", request);
            }
        }
    }
}
```

**What's happening:**
- `Accept` - Client accepts an offer (checks if it can handle the MIME type)
- `Receive` - Client requests the actual data (we write it to the provided file descriptor)
- `Finish` - Client finishes a drag operation
- `SetActions` - Client sets preferred/accepted drag actions

**Important:** The `Receive` request is where the actual data transfer happens. We need to:
1. Get the data from the source
2. Write it to the file descriptor provided by the client

---

### Step 9.7: Register the Global

Add the global registration in `main.rs`:

```rust
// src/main.rs
use wayland_protocols::wayland::server::wl_data_device_manager::WlDataDeviceManager;

// In main(), after registering xdg_wm_base:
display_handle.create_global::<CompositorState, WlDataDeviceManager, _>(3, ());
tracing::debug!("wl_data_device_manager global registered");
```

**Version:** Data device manager version 3 is standard. Version 1-2 are older, version 3 adds drag & drop actions.

---

### Step 9.8: Basic Selection Handling (Simplified)

For a basic implementation, we can track the current selection source:

```rust
// In CompositorState:
pub struct CompositorState {
    pub surfaces: HashSet<ObjectId>,
    pub current_selection: Option<ObjectId>, // TODO: track current selection source
}
```

When a client calls `set_selection`, we store it. When another client's data device is created, we send a selection event. This is simplified - a full implementation would:
- Track selection per seat
- Send selection events to all data devices
- Handle data transfer via file descriptors
- Support drag & drop operations

---

### Summary

After Step 9, your compositor can:
- ✅ Register `wl_data_device_manager` global
- ✅ Handle client binding to data device manager
- ✅ Create data sources (for copying)
- ✅ Create data devices (for pasting)
- ✅ Handle selection changes (clipboard)
- ✅ Handle drag & drop operations (basic)

**What's next:**
- Implement full selection tracking
- Implement data transfer via file descriptors
- Add drag & drop visual feedback
- Support multiple MIME types
- Handle primary selection (middle-click paste)

---

### Alternatives

**Alternative 1: Using Smithay's DataDeviceState**

Instead of manual implementation:

```rust
use smithay::wayland::data_device::DataDeviceState;

let data_device_state = DataDeviceState::new::<CompositorState>(&display_handle);
```

**Pros:**
- Much simpler
- Handles all protocol details
- Full clipboard/drag-drop support

**Cons:**
- Requires Smithay
- Less control

**Alternative 2: Minimal Implementation**

For a minimal compositor, you can skip data device manager if you don't need clipboard support. However, most applications expect it.

---

### Research Areas

**Learn about:**
- **MIME Types**: text/plain, text/html, image/png, etc.
- **File Descriptors**: How data is transferred via FDs
- **Selection vs Clipboard**: Primary selection (middle-click) vs clipboard (Ctrl+C)
- **Drag & Drop**: How drag operations work
- **Data Transfer**: Reading/writing data to file descriptors

**Resources:**
- [Wayland Protocol: wl_data_device_manager](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_data_device_manager)
- [Wayland Protocol: wl_data_device](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_data_device)
- [Wayland Protocol: wl_data_source](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_data_source)
- [wayland-protocols Data Device](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/stable/wayland/wayland.xml)
- Search: "wayland clipboard rust"
- Search: "wayland-server wl_data_device_manager example"
- Search: "wayland data transfer file descriptor"

**What to research:**
- How does clipboard work in Wayland?
- How do you transfer data via file descriptors?
- What are MIME types and how do you handle them?
- How does drag & drop work?
- How do you implement primary selection?

---

**Congratulations!** You've now registered all the essential Wayland globals:
- ✅ `wl_compositor` - Surface creation
- ✅ `wl_seat` - Input devices
- ✅ `wl_output` - Display information
- ✅ `wl_shm` - Shared memory buffers
- ✅ `xdg_wm_base` - Window management
- ✅ `wl_data_device_manager` - Clipboard & drag & drop

---

## Complete Code Example with Smithay

Here's a complete example using Smithay (like mwm) with all essential protocols registered:

### Option B: Using Smithay (mwm's Approach - Recommended)

```rust
use smithay::{
    reexports::{
        calloop::{
            generic::Generic,
            EventLoop, Interest, Mode, PostAction,
        },
        wayland_server::{
            backend,
            protocol::wl_surface::WlSurface,
            Client, Display,
        },
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{CompositorClientState, CompositorHandler, CompositorState},
        shell::xdg::{XdgShellHandler, XdgShellState},
        shm::{ShmHandler, ShmState},
    },
    input::{
        pointer::CursorImageStatus,
        SeatHandler, SeatState,
    },
    delegate_compositor, delegate_seat, delegate_shm,
    delegate_xdg_shell,
    wayland::socket::ListeningSocketSource,
};
use std::os::unix::prelude::AsRawFd;
use std::sync::Arc;
use std::os::fd::{OwnedFd, FromRawFd};

mod setup_tracing;
use crate::setup_tracing::setup_tracing;

// Client data associated with Wayland clients
#[derive(Default)]
struct ClientData {
    compositor_state: CompositorClientState,
}

impl backend::ClientData for ClientData {}

#[derive(Debug)]
struct State {
    compositor_state: CompositorState,
    shm_state: ShmState,
    xdg_shell_state: XdgShellState,
    seat_state: SeatState<Self>,
}

// Implement required handlers
impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer) {}
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientData>().unwrap().compositor_state
    }

    fn commit(&mut self, _surface: &WlSurface) {
        // Called when client commits a surface
    }
}
delegate_compositor!(State);

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}
delegate_shm!(State);

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _: &smithay::input::Seat<Self>, _: CursorImageStatus) {}
    fn focus_changed(&mut self, _: &smithay::input::Seat<Self>, _: Option<&WlSurface>) {}
}
delegate_seat!(State);

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface) {
        tracing::info!("New window created");
    }

    fn toplevel_destroyed(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface) {
        tracing::info!("Window destroyed");
    }

    fn new_popup(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::wayland::shell::xdg::PositionerState) {}
    fn move_request(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial) {}
    fn resize_request(&mut self, _: smithay::wayland::shell::xdg::ToplevelSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial, _: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge) {}
    fn grab(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat, _: smithay::utils::Serial) {}
    fn reposition_request(&mut self, _: smithay::wayland::shell::xdg::PopupSurface, _: smithay::wayland::shell::xdg::PositionerState, _: u32) {}
}
delegate_xdg_shell!(State);

// Data struct for the event loop
struct Data {
    display: Display<State>,
    state: State,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting the MATTLAND Rust compositor!");

    // Create event loop
    let mut event_loop: EventLoop<Data> = EventLoop::try_new()?;

    // Create display
    let mut display: Display<State> = Display::new()?;
    let dh = display.handle();

    // Create socket
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();

    // Register socket
    event_loop.handle().insert_source(socket, |stream, _, data| {
        data.display.handle().insert_client(stream, Arc::new(ClientData::default())).unwrap();
        tracing::info!("New client connected");
    })?;

    // Register display backend
    let poll_fd_raw = display.backend().poll_fd().as_raw_fd();
    let owned_fd = unsafe { OwnedFd::from_raw_fd(poll_fd_raw) };
    event_loop.handle().insert_source(
        Generic::new(owned_fd, Interest::READ, Mode::Level),
        |_, _, data| {
            data.display.dispatch_clients(&mut data.state).unwrap();
            Ok(PostAction::Continue)
        },
    )?;

    // Create all global objects (like mwm does)
    let compositor_state = CompositorState::new::<State>(&dh);
    let shm_state = ShmState::new::<State>(&dh, vec![]);
    let xdg_shell_state = XdgShellState::new::<State>(&dh);
    let mut seat_state = SeatState::<State>::new();
    
    // Create seat with keyboard and pointer
    let mut seat = seat_state.new_wl_seat(&dh, "mattland_seat");
    seat.add_keyboard(Default::default(), 500, 500)?;
    seat.add_pointer();

    // Create state
    let state = State {
        compositor_state,
        shm_state,
        xdg_shell_state,
        seat_state,
    };

    let mut data = Data { state, display };

    // Set environment variable
    std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    tracing::info!("WAYLAND_DISPLAY set to: {:?}", socket_name);

    // Run event loop
    tracing::info!("Starting event loop...");
    event_loop.run(None, &mut data, |_| {})?;

    Ok(())
}
```

**What this gives you:**
- ✅ `wl_compositor` - Registered automatically via `CompositorState`
- ✅ `wl_shm` - Registered automatically via `ShmState`
- ✅ `xdg_wm_base` - Registered automatically via `XdgShellState`
- ✅ `wl_seat` - Registered automatically via `SeatState::new_wl_seat()`
- ✅ All protocol handlers implemented via delegate macros
- ✅ Much simpler than wayland-server directly!

**Note:** `wl_output` and `wl_data_device_manager` are optional for basic functionality. You can add them later when needed.

**Next Steps:**
- ✅ Basic window rendering (see GUIDE_3.md) - **COMPLETED!**
- Add input handling (keyboard, pointer events)
- Implement window management (move, resize, minimize)
- Add compositor features (workspaces, tiling, etc.)
- Add outputs when you have display hardware
- Add data device manager for clipboard support

**Important Notes:**
- Smithay handles all global registration automatically
- Just create the state objects and implement the handler traits
- Use `delegate_*` macros to implement required protocol traits
- Much simpler than wayland-server directly!

