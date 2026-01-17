# Building a Wayland Compositor in Rust - Complete Guide

This guide walks you through building a Wayland compositor from scratch, following the patterns from `mwm` (a Wayland compositor written in Rust using Smithay). We'll build it step by step, explaining every concept.

## Table of Contents

1. [What is a Wayland Compositor?](#what-is-a-wayland-compositor)
2. [Project Setup](#project-setup)
3. [Creating the Display](#creating-the-display)
4. [Creating the Socket](#creating-the-socket)
5. [Setting Up Logging](#setting-up-logging)
6. [Understanding Arc and Mutex](#understanding-arc-and-mutex)
7. [Setting Up the Event Loop](#setting-up-the-event-loop)
8. [Accepting Clients](#accepting-clients)
9. [Dispatching Protocol Messages](#dispatching-protocol-messages)
10. [What's Next?](#whats-next)

---

## What is a Wayland Compositor?

### The Difference: X11 vs Wayland

**X11 (for comparison):**
- You connect TO an existing X server
- You receive events FROM the server
- The server manages windows, you manage them

**Wayland (like mwm):**
- You ARE the server (compositor)
- Clients connect TO you
- You create and manage everything

**Note:** `mwm` is a Wayland compositor that uses Smithay (a high-level Wayland framework). This guide covers **both approaches**:
- **Option A**: Using `wayland-server` directly (lower-level) to understand the fundamentals
- **Option B**: Using `smithay` (higher-level, like mwm) for a cleaner, more convenient API

Both approaches are shown side-by-side throughout this guide, so you can choose which one fits your needs!

### Key Concepts

1. **Display**: The core Wayland server object (like X11's Display, but you create it)
2. **Socket**: Unix socket where clients connect (like `wayland-0`)
3. **Event Loop**: Processes incoming connections and protocol messages
4. **Protocol Messages**: Wayland uses a protocol - clients send requests, you respond

### Alternative Approaches to Building a Compositor

#### Option 1: Low-level (This Guide)
- **Library**: `wayland-server` (what we use)
- **Pros**: Full control, understand everything, minimal dependencies
- **Cons**: More code to write, need to handle more yourself
- **Best for**: Learning, custom compositors, understanding internals

#### Option 2: High-level Framework (mwm's approach)
- **Library**: `smithay` (what mwm uses)
- **Pros**: Less code, handles DRM/input/rendering, more features, convenient helpers
- **Cons**: Less control, more dependencies, harder to understand internals
- **Best for**: Building full-featured compositors quickly
- **Note**: mwm uses Smithay, which wraps `wayland-server` and provides higher-level abstractions

#### Option 3: Very High-level Framework
- **Library**: `wlroots-rs`
- **Pros**: Even more features, handles everything
- **Cons**: Least control, most dependencies
- **Best for**: Building compositors like Sway, River

#### Option 4: Hybrid Approach
- **Library**: `wayland-server` + `wlroots` for specific parts
- **Pros**: Control where needed, help where needed
- **Cons**: More complex, need to understand both
- **Best for**: Custom compositors with specific needs

**This guide covers both Option 1 and Option 2** - you'll see examples for both `wayland-server` (Option A) and `smithay` (Option B, like mwm) throughout. The concepts are the same, just different levels of abstraction.

---

## Project Setup

### Step 1: Create a New Rust Project

```bash
cargo new mattland-rust
cd mattland-rust
```

### Step 2: Add Dependencies to `Cargo.toml`

You have two options: use `wayland-server` directly (lower-level) or use `smithay` (higher-level, like mwm).

#### Option A: Using wayland-server Directly (Lower-level)

```toml
[package]
name = "mattland-rust"
version = "0.1.0"
edition = "2021"

[dependencies]
wayland-server = "0.31.10"
calloop = "0.14.3"
tracing = "0.1.44"
tracing-subscriber = "0.3.22"
```

**What each dependency does:**
- `wayland-server`: The Wayland server library (like `xcb` for X11)
- `calloop`: Event loop library (like tokio, but designed for Wayland)
- `tracing` + `tracing-subscriber`: Logging (like mwm uses)

**Pros:**
- Full control, understand everything
- Minimal dependencies
- Learn the fundamentals

**Cons:**
- More boilerplate code
- Need to handle more yourself

#### Option B: Using Smithay (mwm's Approach - Higher-level)

```toml
[package]
name = "mattland-rust"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "1.0"
tracing = "0.1"
tracing-subscriber = "0.3"

[dependencies.smithay]
version = "0.3"
git = "https://github.com/smithay/smithay.git"
rev = "3aab047"  # Same revision as mwm uses
```

**What each dependency does:**
- `smithay`: Wayland compositor framework (includes wayland-server, calloop, etc.)
- `anyhow`: Error handling (like mwm uses)
- `tracing` + `tracing-subscriber`: Logging

**Why from Git?**
- Smithay hasn't had a release in a while
- mwm uses a specific Git revision
- You get the latest features

**Pros:**
- Less boilerplate code
- Built-in helpers for common tasks
- Easier to get started
- What mwm uses

**Cons:**
- Less control over internals
- More dependencies
- Harder to understand what's happening under the hood

**What Smithay provides:**
- `ListeningSocketSource` - Easier socket handling
- `CompositorState`, `ShmState`, etc. - State management helpers
- `Seat`, `SeatState` - Input handling
- `Space`, `Window` - Desktop abstractions
- Backend helpers (winit, DRM, etc.)

**Note:** Smithay re-exports `wayland-server` and `calloop`, so you can still access them via:
- `smithay::reexports::wayland_server`
- `smithay::reexports::calloop`

### Which Should You Choose?

- **Start with Option A** if you want to understand the fundamentals
- **Start with Option B** if you want to build like mwm and get started faster
- **You can always switch later** - the concepts are the same

**This guide continues with Option A first**, then shows how to do it with Option B (Smithay) in later sections.

---

## Creating the Display

### What is a Display?

The `Display` is the core of your Wayland server. It's like the X server itself - it manages clients, resources, and protocol state.

### Step 1: Create the Display

#### Option A: Using wayland-server Directly

In `src/main.rs`:

```rust
use wayland_server::Display;

#[derive(Debug)]
struct CompositorState {
    // Your compositor's state will go here
    // (windows, workspaces, etc.)
}

fn main() {
    // Create the display (you ARE the server now!)
    let display: Display<CompositorState> = Display::new()
        .expect("Failed to create display");
    
    println!("Display created!");
}
```

**What's happening:**
- `Display::new()` creates the Wayland server
- The `<CompositorState>` is a type parameter - your state type
- Unlike X11 where you `connect()`, here you `new()` - you're creating the server

**Why CompositorState?**
- Wayland needs to know what data you'll store per-client
- This is like `mwm`'s `Clients` struct - it holds your compositor's state

#### Option B: Using Smithay (mwm's Approach)

In `src/main.rs`:

```rust
use smithay::reexports::wayland_server::Display;

#[derive(Debug)]
struct State {
    // Your compositor's state will go here
    // (windows, workspaces, etc.)
}

fn main() -> anyhow::Result<()> {
    // Create the display (same as Option A, but via Smithay's re-export)
    let mut display: Display<State> = Display::new()?;
    
    println!("Display created!");
    Ok(())
}
```

**What's different?**
- Uses `smithay::reexports::wayland_server::Display` instead of `wayland_server::Display`
- Same `Display::new()` call - Smithay just re-exports it
- mwm uses `anyhow::Result` for error handling (cleaner than `expect()`)

**Why the same?**
- Smithay doesn't change the Display API
- It's the same underlying `wayland-server` library
- Smithay just makes it easier to import

### Step 2: Get the Display Handle

#### Option A: Using wayland-server Directly

```rust
let display_handle = display.handle();
```

#### Option B: Using Smithay (mwm's Approach)

```rust
let display_handle = display.handle();
// Same! No difference
```

**What's a handle?**
- A handle is a lightweight reference to the display
- It can be cloned and shared
- Used for operations that don't need the full display

**Comparison to mwm:**
- In mwm: Uses `Display<state::State>` just like we do
- The handle is used the same way: `display.handle()`
- mwm stores it in a `Data` struct that's passed to event loop callbacks

### Alternatives to wayland-server

#### Option 1: wlroots-rs (Higher-level Framework)

```rust
// Cargo.toml
[dependencies]
wlroots = "0.16"

// More high-level, handles more for you
// But less control, more dependencies
```

**Pros:**
- Handles DRM, input, rendering for you
- More features out of the box
- Used by Sway, River compositors

**Cons:**
- Less control
- More dependencies
- Harder to understand what's happening

**When to use:** When you want a full-featured compositor quickly

**Research:**
- [wlroots documentation](https://docs.rs/wlroots/)
- Search: "wlroots rust compositor tutorial"

#### Option 2: smithay (Rust-native Wayland Framework)

```rust
// Cargo.toml
[dependencies]
smithay = "0.5"

// Rust-native, no C dependencies
// More Rust-idiomatic
```

**Pros:**
- Pure Rust (no C bindings)
- More Rust-idiomatic API
- Good documentation

**Cons:**
- Different API than wayland-server
- Less mature ecosystem
- Different patterns

**When to use:** When you want pure Rust, Rust-idiomatic code

**Research:**
- [smithay documentation](https://docs.rs/smithay/)
- Search: "smithay compositor tutorial"

### Research Areas for Wayland Display

**Learn about:**
- **Wayland Protocol**: How the protocol works
- **Display Server Architecture**: How compositors are structured
- **Client-Server Model**: How Wayland clients communicate
- **Resource Management**: How Wayland manages objects

**Resources:**
- [Wayland Protocol Specification](https://wayland.freedesktop.org/docs/html/)
- [wayland-server documentation](https://docs.rs/wayland-server/)
- [Wayland Book](https://wayland-book.com/)
- Search: "wayland compositor architecture"
- Search: "wayland protocol tutorial"
- Search: "rust wayland compositor examples"

---

## Creating the Socket

### What is a Socket?

A Unix socket is how clients connect to your compositor. It's like a door - clients knock, you let them in.

### Step 1: Create the Socket

#### Option A: Using wayland-server Directly

```rust
use wayland_server::ListeningSocket;

let socket = ListeningSocket::bind_auto("wayland", 0..9)
    .expect("Failed to create socket");
```

**What's happening:**
- `bind_auto()` creates a socket in `$XDG_RUNTIME_DIR`
- Tries names: `wayland-0`, `wayland-1`, etc. until one works
- Returns the socket object

**The socket file:**
- Created at: `/run/user/1000/wayland-0` (usually)
- Clients will connect to this file

#### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::wayland::socket::ListeningSocketSource;

let socket = ListeningSocketSource::new_auto()?;
let socket_name = socket.socket_name().to_os_string();
```

**What's different?**
- `ListeningSocketSource::new_auto()` from Smithay
- This implements `calloop::EventSource` directly (no need for `Generic::new()`)
- Can be inserted directly into event loop: `event_loop.handle().insert_source(socket, callback)?`
- More convenient than wrapping with `Generic::new()`

**Why Smithay's approach is better:**
- Less boilerplate - no need to manually wrap with `Generic`
- Directly integrates with calloop event loop
- This is exactly how mwm does it

### Step 2: Get the Socket Name and Set Environment Variable

#### Option A: Using wayland-server Directly

```rust
let socket_name = socket.socket_name()
    .expect("Socket has no name")
    .to_string_lossy()
    .to_string();

// Tell clients where to connect
unsafe {
    std::env::set_var("WAYLAND_DISPLAY", &socket_name);
}
```

#### Option B: Using Smithay (mwm's Approach)

```rust
// socket_name already obtained from socket.socket_name().to_os_string()
// Set the environment variable (like mwm does)
std::env::set_var("WAYLAND_DISPLAY", &socket_name);
```

**Why set the environment variable?**
- Clients read `WAYLAND_DISPLAY` to know which socket to use
- Like X11's `DISPLAY=:0`
- In newer Rust versions, `set_var` requires `unsafe` block

### Step 3: Get the File Descriptor (wayland-server only)

**Note:** With Smithay's `ListeningSocketSource`, you don't need to manually get the FD - it's handled automatically when you insert it into the event loop.

#### Option A: Using wayland-server Directly

```rust
use std::os::fd::AsFd;

let socket_fd = socket.as_fd();
```

**What's a file descriptor (FD)?**
- A number representing an open file/socket
- Used by the OS to track I/O resources
- We'll monitor this FD to know when clients connect

**Why do we need it?**
- The event loop needs to monitor this FD
- When it becomes "readable", a client is trying to connect

### Alternatives for Socket Creation

#### Option 1: Manual Socket Binding

```rust
use std::path::PathBuf;
use wayland_server::ListeningSocket;

// Create specific socket name
let socket_path = PathBuf::from("/run/user/1000/my-compositor");
let socket = ListeningSocket::bind(&socket_path)
    .expect("Failed to bind socket");
```

**Pros:**
- Full control over socket name
- Predictable location
- Good for testing

**Cons:**
- Need to manage path yourself
- Might conflict if already exists
- Less flexible

**When to use:** When you need a specific socket name

#### Option 2: Using Unix Domain Sockets Directly

```rust
use std::os::unix::net::{UnixListener, UnixStream};

let listener = UnixListener::bind("/run/user/1000/wayland-0")?;

// Accept manually
match listener.accept() {
    Ok((stream, _addr)) => {
        // Handle client
    }
    Err(e) => {
        // Handle error
    }
}
```

**Pros:**
- Standard library (no extra dependency)
- Full control
- Simple API

**Cons:**
- Need to handle Wayland protocol yourself
- More manual work
- Less integrated with wayland-server

**When to use:** When building custom protocol handling

**Research:**
- Unix domain sockets
- Search: "rust unix socket tutorial"

### Research Areas for Sockets

**Learn about:**
- **Unix Domain Sockets**: How they work
- **XDG_RUNTIME_DIR**: What it is and why it's used
- **Socket Permissions**: Security considerations
- **IPC (Inter-Process Communication)**: How processes communicate

**Resources:**
- [Unix Domain Sockets](https://man7.org/linux/man-pages/man7/unix.7.html)
- [XDG Base Directory Specification](https://specifications.freedesktop.org/basedir-spec/basedir-spec-latest.html)
- Search: "unix domain sockets explained"
- Search: "wayland socket security"

---

## Setting Up Logging

### Why Use Tracing Instead of println!?

`tracing` gives you:
- Log levels (trace, debug, info, warn, error)
- Timestamps
- Better for production code
- Same as mwm uses

### Step 1: Create a Setup Function

Create `src/setup_tracing.rs`:

```rust
use tracing::Level;
use tracing_subscriber::FmtSubscriber;

pub fn setup_tracing() {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::TRACE)  // Show all logs
        .finish();
    
    tracing::subscriber::set_global_default(subscriber)
        .expect("setting default subscriber failed");
}
```

**What's happening:**
- `FmtSubscriber`: Formats logs nicely
- `with_max_level(Level::TRACE)`: Show everything (debug, info, etc.)
- `set_global_default()`: Makes it the default logger

### Step 2: Use It in main.rs

```rust
mod setup_tracing;
use crate::setup_tracing::setup_tracing;

fn main() {
    setup_tracing();  // Setup FIRST, before any logs
    
    tracing::info!("Starting compositor!");
    tracing::debug!("Display created");
    // etc.
}
```

**Replace println! with:**
- `tracing::info!()` - General information
- `tracing::debug!()` - Detailed debugging
- `tracing::warn!()` - Warnings
- `tracing::error!()` - Errors

### Alternatives to Tracing

#### Option 1: Simple println! (For Learning)

```rust
fn main() {
    println!("Starting compositor!");
    eprintln!("Error: something went wrong");
}
```

**Pros:**
- Simplest possible
- No dependencies
- Good for learning

**Cons:**
- No log levels
- No timestamps
- Hard to filter in production

**When to use:** Learning, prototyping, very simple programs

#### Option 2: The `log` Crate (Standard Rust Logging)

```rust
// Cargo.toml
[dependencies]
log = "0.4"
env_logger = "0.11"

// main.rs
use log;

fn main() {
    env_logger::init();
    
    log::info!("Starting compositor!");
    log::debug!("Display created");
    log::error!("Something went wrong");
}
```

**Control with environment variable:**
```bash
RUST_LOG=debug cargo run
RUST_LOG=info cargo run
```

**Pros:**
- Standard Rust logging facade
- Simple API
- Works with many backends (env_logger, syslog, etc.)

**Cons:**
- Less features than tracing
- No structured logging
- No spans

**When to use:** When you want standard logging, simpler than tracing

#### Option 3: Custom Logger

```rust
struct SimpleLogger;

impl log::Log for SimpleLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            println!("[{}] {}", record.level(), record.args());
        }
    }
    
    fn flush(&self) {}
}

fn main() {
    log::set_logger(&SimpleLogger).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    
    log::info!("Starting compositor!");
}
```

**Pros:**
- Full control
- No dependencies
- Customize exactly how you want

**Cons:**
- More code to write
- Need to implement the trait yourself

**When to use:** When you need very specific logging behavior

### Research Areas for Logging

**Learn about:**
- **Structured logging**: Adding fields to logs (tracing supports this)
- **Log aggregation**: Sending logs to external systems
- **Performance**: How logging affects performance
- **Log rotation**: Managing log file sizes

**Resources:**
- [tracing documentation](https://docs.rs/tracing/)
- [log crate documentation](https://docs.rs/log/)
- [Rust Logging Book](https://rust-lang.github.io/log/)
- Search: "rust logging best practices"

---

## Understanding Arc and Mutex

### Why Do We Need These?

Rust's ownership rules say: only one owner, only one mutable borrow at a time.

But we need to:
- Share the socket between main() and a callback
- Share the display between main() and a callback
- Allow mutation safely

### Arc = Shared Ownership

**Arc** = "Atomically Reference Counted"
- Multiple owners can share the same data
- Like a shared pointer in C++
- Thread-safe reference counting

**Example:**
```rust
use std::sync::Arc;

let socket = ListeningSocket::bind_auto(...)?;
let socket_arc = Arc::new(socket);  // Wrap in Arc

// Now we can clone the Arc (not the socket itself)
let socket_clone = socket_arc.clone();  // Both point to same socket
```

**Why we need it:**
- The callback needs access to the socket
- But the socket is created in `main()`
- `Arc` lets us share it

### Mutex = Safe Mutation

**Mutex** = "Mutual Exclusion"
- Only one thing can access the data at a time
- Locks when you access, unlocks when done
- Prevents data races

**Example:**
```rust
use std::sync::Mutex;

let data = Arc::new(Mutex::new(42));

// To read/write, you must lock
let mut value = data.lock().unwrap();
*value = 100;  // Modify
// Lock automatically released here
```

**Why we need it:**
- We need mutable access to the display
- But multiple places might need it
- `Mutex` ensures only one at a time

### Arc<Mutex<>> = Shared Mutable Data

**Combined:**
```rust
let display = Arc::new(Mutex::new(Display::new()?));

// Share it
let display_clone = display.clone();

// Use it (in a callback)
let mut display = display_clone.lock().unwrap();
let backend = display.backend();  // Now we can use it
```

**This is exactly what mwm does:**
```rust
// mwm uses:
let conn = Arc::new(xcb_util::ewmh::Connection::connect(...)?);
let clients = Arc::new(Mutex::new(Clients::new(...)));
```

**It's the same pattern!** Just Rust's way of sharing mutable data safely.

### When Do You Need Mutex? A Simple Rule

**The key question:** Does the method you call need `&mut self` (mutable) or just `&self` (immutable)?

#### Example 1: Socket (No Mutex Needed)

```rust
// In your code:
let socket = ListeningSocket::bind_auto("wayland", 0..9)?;
let socket_arc = Arc::new(socket);  // ✅ Just Arc!

// Later, in callback:
state.socket.accept()  // This method signature: accept(&self) - only needs &self
```

**Why no Mutex?**
- `socket.accept()` only needs `&self` (immutable reference)
- It doesn't modify the socket, just reads from it
- `Arc<>` is enough for sharing

#### Example 2: Display (Mutex Needed)

```rust
// In your code (later):
let display = Display::new()?;
let display_arc = Arc::new(Mutex::new(display));  // ✅ Needs Mutex!

// Later, in callback:
let mut display = display_arc.lock().unwrap();
let backend = display.backend();  // This method signature: backend(&mut self) - needs &mut self!
```

**Why Mutex?**
- `display.backend()` needs `&mut self` (mutable reference)
- It needs to modify internal state
- `Arc<Mutex<>>` allows safe mutable access

### Quick Decision Guide

| What you're doing | Needs Mutex? | Why |
|------------------|--------------|-----|
| `socket.accept()` | ❌ No | Only needs `&self` |
| `socket.socket_name()` | ❌ No | Only needs `&self` |
| `display.backend()` | ✅ Yes | Needs `&mut self` |
| `display.handle()` | ❌ No | Only needs `&self` |
| `display.dispatch_clients()` | ✅ Yes | Needs `&mut self` |

### Visual Comparison

**Just Arc (immutable operations):**
```rust
let socket_arc = Arc::new(socket);

// Multiple places can use it simultaneously
socket_arc.accept()  // ✅ OK - read-only
socket_arc.accept()  // ✅ OK - read-only (can happen at same time)
```

**Arc<Mutex<>> (mutable operations):**
```rust
let display_arc = Arc::new(Mutex::new(display));

// Only ONE place can use it at a time
let mut d1 = display_arc.lock().unwrap();  // 🔒 Locked
d1.backend();  // ✅ OK
// d1 goes out of scope, lock released

let mut d2 = display_arc.lock().unwrap();  // 🔒 Locked (now)
d2.backend();  // ✅ OK
```

**The lock ensures:** Only one callback can mutate the display at a time, preventing data races.

### Alternatives to Arc<Mutex<>>

#### Option 1: Rc<RefCell<>> (Single-threaded)

```rust
use std::rc::Rc;
use std::cell::RefCell;

let display = Rc::new(RefCell::new(Display::new()?));

// In callback (single-threaded only):
let mut display = display.borrow_mut();
let backend = display.backend();
```

**Pros:**
- No mutex overhead
- Simpler API
- Faster (no locking)

**Cons:**
- **NOT thread-safe** (panics if misused)
- Can't use across threads
- Runtime borrow checking (can panic)

**When to use:** Single-threaded code only, when performance matters

**Research:**
- Rust book: Interior Mutability
- Search: "Rc vs Arc rust"

#### Option 2: Channels (Message Passing)

```rust
use std::sync::mpsc;

let (tx, rx) = mpsc::channel();

// In main thread:
loop {
    match rx.try_recv() {
        Ok(message) => {
            // Handle message
        }
        Err(_) => {}
    }
}

// In callback:
tx.send(Message::AcceptClient(stream)).unwrap();
```

**Pros:**
- No locks needed
- Clear ownership
- Thread-safe by design

**Cons:**
- More complex architecture
- Need to design message types
- Can be slower for frequent access

**When to use:** When you want to avoid locks, actor pattern

**Research:**
- Rust book: Channels
- Search: "rust channels vs mutex"

#### Option 3: RwLock (Multiple Readers)

```rust
use std::sync::RwLock;

let display = Arc::new(RwLock::new(Display::new()?));

// Multiple readers:
let display = display.read().unwrap();  // Can have many
let backend = display.backend();

// Single writer:
let mut display = display.write().unwrap();  // Exclusive
```

**Pros:**
- Multiple readers simultaneously
- Better for read-heavy workloads
- More flexible than Mutex

**Cons:**
- More complex
- Can deadlock if not careful
- Slightly more overhead

**When to use:** When you have many readers, few writers

**Research:**
- Search: "RwLock vs Mutex rust"
- Search: "rust concurrency primitives"

#### Option 4: Avoid Sharing (Restructure)

```rust
// Instead of sharing, pass everything through callbacks
event_loop.run(None, &mut state, |event| {
    // Everything you need is in state or event
    // No need for Arc<Mutex<>>
});
```

**Pros:**
- Simplest possible
- No locks needed
- Best performance

**Cons:**
- Requires restructuring code
- Not always possible
- Can make code more complex

**When to use:** When you can restructure to avoid sharing

### Simple Rule of Thumb

**Ask yourself:**
1. **Do I need to share this between multiple places?** → Use `Arc<>`
2. **Do the methods I call need `&mut self`?** → Wrap in `Mutex<>`

**Examples from your compositor:**

```rust
// Socket: share it, but methods only need &self
let socket_arc = Arc::new(socket);  // ✅ Just Arc

// Display: share it, AND methods need &mut self
let display_arc = Arc::new(Mutex::new(display));  // ✅ Arc + Mutex

// CompositorState: share it, AND you'll modify it
let state_arc = Arc::new(Mutex::new(CompositorState {}));  // ✅ Arc + Mutex
```

**Common mistake:**
```rust
// ❌ WRONG - trying to use display without Mutex
let display_arc = Arc::new(display);
display_arc.backend();  // ERROR: needs &mut self but only have &self!

// ✅ CORRECT - use Mutex
let display_arc = Arc::new(Mutex::new(display));
let mut display = display_arc.lock().unwrap();
display.backend();  // OK - now have &mut self
```

### Research Areas for Concurrency

**Learn about:**
- **Ownership and Borrowing**: Rust's core concepts
- **Send and Sync traits**: What can cross threads
- **Deadlocks**: How to avoid them
- **Lock-free programming**: Alternatives to mutexes

**Resources:**
- [Rust Book: Concurrency](https://doc.rust-lang.org/book/ch16-00-concurrency.html)
- [Rust Book: Smart Pointers](https://doc.rust-lang.org/book/ch15-00-smart-pointers.html)
- Search: "rust ownership explained"
- Search: "rust arc mutex when to use"
- Search: "rust concurrency patterns"

---

## Setting Up the Event Loop

### What is an Event Loop?

An event loop:
1. Waits for events (client connects, messages arrive)
2. Calls your callbacks when events happen
3. Repeats forever

**Comparison to mwm:**
```rust
// mwm's event loop:
loop {
    if let Some(event) = self.conn.wait_for_event() {
        Self::handle(...);  // Process event
    }
}
```

### Step 1: Create a State Struct

**Why do you need this?**
- The event loop needs to pass data to your callbacks
- Callbacks need access to the socket, display, etc.
- The `State` struct holds everything callbacks need

#### Option A: Using wayland-server Directly

```rust
#[derive(Debug)]
struct State {
    socket: Arc<ListeningSocket>,              // For accepting clients
    display: Arc<Mutex<Display<CompositorState>>>,  // For dispatching messages
    display_handle: DisplayHandle,             // For adding clients
    compositor_state: Arc<Mutex<CompositorState>>, // Your compositor's state
}

// In main(), create the state:
let state = State {
    socket: socket_arc.clone(),
    display: display_arc.clone(),
    display_handle: display_handle.clone(),
    compositor_state: compositor_state_arc.clone(),
};
```

#### Option B: Using Smithay (mwm's Approach)

```rust
// Data struct for the event loop (like mwm's data::Data)
struct Data {
    display: Display<State>,
    state: State,
}

#[derive(Debug)]
struct State {
    // Your compositor's state will go here
    // (windows, workspaces, etc.)
}

// In main(), create the data:
let mut data = Data {
    state: State {},
    display,
};
```

**Why these fields?**
- **wayland-server**: Need separate fields for socket, display, handles, etc.
- **Smithay**: Simpler - just `display` and `state` (like mwm's `Data` struct)
- `display`: For dispatching protocol messages and managing clients
- `state`: Your compositor's state (windows, workspaces, etc.)

### Step 2: Create the Event Loop

#### Option A: Using wayland-server Directly

```rust
use calloop::{EventLoop, PostAction, Mode, Interest};
use calloop::generic::Generic;
use std::os::fd::AsFd;

// Create the event loop with your State type
let mut event_loop: EventLoop<State> = EventLoop::try_new()
    .expect("Failed to create event loop");

let loop_handle = event_loop.handle();
```

#### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::reexports::calloop::EventLoop;

// Create the event loop with Data type (like mwm does)
let mut event_loop: EventLoop<Data> = EventLoop::try_new()?;

let loop_handle = event_loop.handle();
```

**What's happening:**
- `EventLoop<State>` or `EventLoop<Data>`: Event loop that manages your data type
- The type parameter tells the loop what data structure to pass to callbacks
- `loop_handle`: Used to register things to monitor
- **Important**: The type must match your `State`/`Data` struct, NOT `CompositorState`!

### Step 3: Get the Socket File Descriptor

**Before registering, you need the file descriptor:**

```rust
use std::os::fd::AsFd;

// Get the file descriptor from the Arc (Arc<ListeningSocket> implements AsFd)
let socket_fd = socket_arc.as_fd();
```

**Why?**
- The event loop needs to monitor a file descriptor
- When the FD becomes readable, a client is trying to connect
- `Arc<ListeningSocket>` implements `AsFd`, so you can get the FD from it

### Step 4: Register the Socket

#### Option A: Using wayland-server Directly

```rust
loop_handle.insert_source(
    Generic::new(socket_fd, Interest::READ, Mode::Level),
    |_event, _metadata, state| -> Result<PostAction, std::io::Error> {
        // This runs when socket is ready
        tracing::debug!("Socket ready - client connecting");
        
        // Accept new client
        match state.socket.accept() {
            Ok(Some(stream)) => {
                tracing::info!("New client connected");
                
                // Add client to display
                let mut handle = state.display_handle.clone();
                handle.insert_client(stream, Arc::new(()))
                    .expect("Failed to add client");
                
                tracing::info!("Client added to display");
            }
            Ok(None) => {
                // No client available (non-blocking)
            }
            Err(e) => {
                tracing::warn!("Failed to accept client: {}", e);
            }
        }
        
        Ok(PostAction::Continue)  // Keep monitoring
    },
).expect("Failed to register socket");
```

#### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::wayland::socket::ListeningSocketSource;
use std::sync::Arc;

// Add Wayland socket to event loop (like mwm does)
event_loop
    .handle()
    .insert_source(socket, |stream, _, data| {
        // Insert a new client into Display (like mwm does)
        data.display
            .handle()
            .insert_client(stream, Arc::new(()))
            .unwrap();
        tracing::info!("New client connected");
    })?;
```

**Breaking it down:**
- **wayland-server**: Need to wrap socket with `Generic::new()` and manually handle FD
- **Smithay**: `ListeningSocketSource` implements `EventSource` directly - just insert it!
- The closure: Your callback when a client connects
  - **wayland-server**: `state` parameter with socket, display_handle, etc.
  - **Smithay**: `data` parameter with `display` and `state` (simpler!)
- `data.display.handle().insert_client()`: Add the client to the display

**What triggers it:**
- When a client tries to connect, the socket becomes ready
- The event loop calls your callback
- You insert the client into the display

### Step 5: Register Display Backend and Run the Event Loop

**This is the final step - it starts the compositor:**

#### Option A: Using wayland-server Directly

```rust
// Clone the Arcs for use in the dispatch callback
let display_for_dispatch = display_arc.clone();
let compositor_state_for_dispatch = compositor_state_arc.clone();

// Run the event loop (this blocks forever)
event_loop.run(None, &mut state, |_event| {
    // This runs on each loop iteration
    // Dispatch protocol messages from clients
    
    let mut display = display_for_dispatch.lock().unwrap();
    let backend = display.backend();
    let mut compositor_state = compositor_state_for_dispatch.lock().unwrap();
    
    // Process all pending protocol messages
    backend.dispatch_all_clients(&mut *compositor_state)
        .expect("Failed to dispatch");
    
    // Send responses to clients
    backend.flush(None).expect("Failed to flush");
}).expect("Event loop failed");
```

#### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::reexports::calloop::{
    generic::Generic,
    Interest, Mode, PostAction,
};
use std::os::unix::prelude::AsRawFd;
use std::os::fd::{OwnedFd, FromRawFd};

// Add Display to event loop (like mwm does)
// Get the raw fd (like mwm does with as_raw_fd())
let poll_fd_raw = display.backend().poll_fd().as_raw_fd();

// Convert to OwnedFd for newer calloop API
let owned_fd = unsafe { OwnedFd::from_raw_fd(poll_fd_raw) };

event_loop.handle().insert_source(
    Generic::new(
        owned_fd,
        Interest::READ,
        Mode::Level,
    ),
    |_, _, data| {
        // Dispatch requests received from clients (like mwm does)
        data.display.dispatch_clients(&mut data.state).unwrap();
        Ok(PostAction::Continue)
    },
)?;

// Create the data struct (like mwm does)
let mut data = Data { state, display };

// Set the environment variable (like mwm does)
std::env::set_var("WAYLAND_DISPLAY", &socket_name);

// Run the event loop (like mwm does)
event_loop.run(None, &mut data, |_| {})?;
```

**Key differences:**
- **wayland-server**: Dispatch in the main loop callback, need to clone Arcs separately
- **Smithay**: Register display backend as separate event source, simpler `Data` struct
- **Smithay**: `data.display.dispatch_clients()` is cleaner than manual backend handling

**What's happening:**
- `run()` blocks forever, processing events
- `None`: No timeout (wait forever)
- `&mut state`: Your state (can be modified in the callback)
- The closure: Called on each loop iteration
  - This is where you dispatch protocol messages
  - Called even when no events happen (non-blocking dispatch)

**Why clone the Arcs separately?**

This is a common point of confusion! You might ask: "Why clone `display_arc` and `compositor_state_arc` when they're already in `state`?"

**The problem:**
- The `run()` closure needs to capture `display` and `compositor_state` to use them
- But `state` is also being borrowed mutably by `run()`: `&mut state`
- Rust won't let you borrow from inside `state` while `state` itself is borrowed
- This is a borrowing conflict!

**The solution:**
- Clone the Arcs BEFORE calling `run()`
- The closure captures the cloned Arcs directly (not through `state`)
- Now there's no conflict - `state` is borrowed, but the Arcs are separate

**Visual explanation:**
```rust
// ❌ This would cause a borrow conflict:
event_loop.run(None, &mut state, |_event| {
    let display = state.display.lock();  // ERROR: can't borrow from state while state is borrowed!
});

// ✅ This works:
let display_for_dispatch = display_arc.clone();  // Clone BEFORE run()
event_loop.run(None, &mut state, |_event| {
    let display = display_for_dispatch.lock();  // OK: using the clone, not state.display
});
```

**Key insight:**
- `Arc::clone()` is cheap - it just increments a reference count
- Both clones point to the same data
- This is a common pattern in Rust event loops

**This is like mwm's:**
```rust
loop {
    // Process events
    // Dispatch messages
}
```

**Important:** Once you call `run()`, your compositor is running! It will:
1. Wait for clients to connect
2. Accept them when they connect
3. Process their protocol messages
4. Send responses back
5. Repeat forever

### Alternatives to Calloop

#### Option 1: Tokio (Async Runtime)

```rust
// Cargo.toml
[dependencies]
tokio = { version = "1", features = ["full"] }
wayland-server = "0.31"

// main.rs
use tokio::net::UnixListener;

#[tokio::main]
async fn main() {
    let socket = UnixListener::bind("/run/user/1000/wayland-0").unwrap();
    
    loop {
        tokio::select! {
            Ok((stream, _)) = socket.accept() => {
                // Handle new client
            }
            // Handle other async tasks
        }
    }
}
```

**Pros:**
- Very popular, well-documented
- Great for async/await code
- Lots of ecosystem support

**Cons:**
- More complex setup
- Async can be harder to understand
- Overkill for simple compositors

**When to use:** If you want async/await, or already using tokio

**Research:**
- [Tokio tutorial](https://tokio.rs/tokio/tutorial)
- Search: "tokio wayland compositor rust"

#### Option 2: Mio (Low-level Event Loop)

```rust
// Cargo.toml
[dependencies]
mio = { version = "0.8", features = ["os-poll", "net"] }

// main.rs
use mio::{Events, Interest, Poll, Token};
use mio::unix::SourceFd;

let mut poll = Poll::new()?;
let mut events = Events::with_capacity(128);

// Register socket
poll.registry().register(
    &mut SourceFd(&socket_fd.as_raw_fd()),
    Token(0),
    Interest::READABLE,
)?;

loop {
    poll.poll(&mut events, None)?;
    for event in events.iter() {
        match event.token() {
            Token(0) => {
                // Socket is ready
            }
            _ => {}
        }
    }
}
```

**Pros:**
- Very low-level, full control
- Lightweight
- Cross-platform

**Cons:**
- More manual work
- Less convenient than calloop
- Need to manage everything yourself

**When to use:** When you need maximum control, or building your own event loop

**Research:**
- [Mio documentation](https://docs.rs/mio/)
- Search: "mio event loop tutorial"

#### Option 3: Simple Polling Loop (No Library)

```rust
use std::os::unix::io::AsRawFd;
use nix::poll::{poll, PollFd, PollFlags};

loop {
    let mut fds = vec![
        PollFd::new(socket_fd.as_raw_fd(), PollFlags::POLLIN),
        PollFd::new(backend_fd.as_raw_fd(), PollFlags::POLLIN),
    ];
    
    poll(&mut fds, -1).unwrap();
    
    for fd in &fds {
        if fd.revents().unwrap().contains(PollFlags::POLLIN) {
            // Handle event
        }
    }
}
```

**Pros:**
- No dependencies
- Simple concept
- Good for learning

**Cons:**
- Less efficient
- More code to write
- Harder to extend

**When to use:** Learning, very simple cases, understanding the basics

**Research:**
- Unix `poll()` system call
- Search: "rust poll file descriptors"

#### Option 4: Epoll (Linux-specific, Very Fast)

```rust
use std::os::unix::io::AsRawFd;
use epoll::{ControlOptions, Event, Epoll};

let epoll = Epoll::new()?;
epoll.add(socket_fd.as_raw_fd(), Event::new(ControlOptions::EPOLLIN, 0))?;

let mut events = vec![Event::default(); 10];
loop {
    let n = epoll.wait(&mut events, -1)?;
    for event in &events[..n] {
        // Handle event
    }
}
```

**Pros:**
- Very fast (Linux-optimized)
- Low overhead
- Used by many high-performance servers

**Cons:**
- Linux-only
- More complex
- Lower-level API

**When to use:** When performance is critical, Linux-only

**Research:**
- Linux epoll documentation
- Search: "rust epoll tutorial"

### Research Areas for Event Loops

**Learn about:**
- **I/O multiplexing**: How OS manages multiple file descriptors
- **Edge vs Level triggering**: Different event notification modes
- **Reactor pattern**: How event loops work internally
- **Async vs Sync**: When to use which approach

**Resources:**
- [calloop documentation](https://docs.rs/calloop/)
- [Tokio tutorial](https://tokio.rs/tokio/tutorial)
- [Mio guide](https://github.com/tokio-rs/mio)
- Search: "rust event loop patterns"
- Search: "wayland compositor event loop rust"

---

## Accepting Clients

### What Happens When a Client Connects?

1. Client opens the socket file
2. Socket FD becomes readable
3. Your callback fires
4. You call `socket.accept()` to accept them
5. You add them to the display

### Step 1: Store Socket in State

#### Option A: Using wayland-server Directly

```rust
use std::sync::Arc;

struct State {
    socket: Arc<ListeningSocket>,  // Share the socket
    display_handle: DisplayHandle,
    compositor_state: Arc<Mutex<CompositorState>>,
}

// In main():
let socket_arc = Arc::new(socket);
let mut state = State {
    socket: socket_arc.clone(),
    // ...
};
```

#### Option B: Using Smithay (mwm's Approach)

```rust
// With Smithay, the socket is handled automatically by ListeningSocketSource
// No need to store it in State - it's registered directly with the event loop
struct Data {
    display: Display<State>,
    state: State,
}
```

**Why Arc? (wayland-server only)**
- The callback needs access to the socket
- But socket is created in `main()`
- `Arc` lets us share it safely
- **Smithay**: No Arc needed - socket is managed by the event source

### Step 2: Accept in the Callback

#### Option A: Using wayland-server Directly

```rust
loop_handle.insert_source(
    Generic::new(socket_fd, Interest::READ, Mode::Level),
    |_event, _metadata, state| -> Result<PostAction, std::io::Error> {
        // Accept new client
        match state.socket.accept() {
            Ok(Some(stream)) => {
                tracing::info!("New client connected");
                
                // Add to display
                let mut handle = state.display_handle.clone();
                handle.insert_client(stream, Arc::new(()))
                    .expect("Failed to add client");
                
                tracing::info!("Client added to display");
            }
            Ok(None) => {
                // No client available (non-blocking)
            }
            Err(e) => {
                tracing::warn!("Failed to accept: {}", e);
            }
        }
        Ok(PostAction::Continue)
    },
)?;
```

#### Option B: Using Smithay (mwm's Approach)

```rust
// Add Wayland socket to event loop (like mwm does)
event_loop
    .handle()
    .insert_source(socket, |stream, _, data| {
        // Insert a new client into Display (like mwm does)
        data.display
            .handle()
            .insert_client(stream, Arc::new(()))
            .unwrap();
        tracing::info!("New client connected");
    })?;
```

**What's happening:**
- **wayland-server**: Manual `accept()` → check result → `insert_client()`
- **Smithay**: `ListeningSocketSource` handles `accept()` automatically, callback receives `stream` directly
- `insert_client()`: Adds the client to the display
- `Arc::new(())`: Placeholder client data (we'll add real data later)

**Key differences:**
- **wayland-server**: More manual control, need to handle `accept()` yourself
- **Smithay**: Simpler - socket source handles everything, you just get the stream
- **Smithay**: Exactly how mwm does it - cleaner and more convenient

### Alternatives for Client Acceptance

#### Option 1: Blocking Accept (Not Recommended)

```rust
// In a separate thread
loop {
    match socket.accept() {
        Ok(Some(stream)) => {
            // Handle client
        }
        _ => {}
    }
}
```

**Pros:**
- Simpler code
- No event loop needed

**Cons:**
- Blocks the thread
- Can't handle other events
- Poor performance

**When to use:** Never in production, only for learning

#### Option 2: Async Accept (with Tokio)

```rust
use tokio::net::UnixListener;

let listener = UnixListener::bind(path)?;

loop {
    tokio::select! {
        Ok((stream, _)) = listener.accept() => {
            // Handle client
        }
        // Other async tasks
    }
}
```

**Pros:**
- Non-blocking
- Integrates with async code
- Can handle multiple things

**Cons:**
- Requires async runtime
- More complex
- Overkill for simple cases

**When to use:** When using Tokio, async architecture

**Research:**
- Tokio async networking
- Search: "tokio unix socket accept"

### Research Areas for Client Management

**Learn about:**
- **Connection Lifecycle**: How clients connect and disconnect
- **Client Authentication**: Security considerations
- **Resource Limits**: How many clients can connect
- **Client State**: What data to store per-client

**Resources:**
- [Wayland Client-Server Model](https://wayland.freedesktop.org/docs/html/ch04.html)
- Search: "wayland client connection lifecycle"
- Search: "wayland compositor client management"

---

## Dispatching Protocol Messages

### What are Protocol Messages?

Wayland uses a protocol. Clients send requests:
- "Create a surface" (window)
- "Move pointer here"
- "Press key X"

You need to process these messages.

### Step 1: Store Display for Dispatch

#### Option A: Using wayland-server Directly

```rust
// In main(), before the event loop:
let display_arc = Arc::new(Mutex::new(display));
let compositor_state_arc = Arc::new(Mutex::new(CompositorState {}));

// Clone for use in callback
let display_for_dispatch = display_arc.clone();
let compositor_state_for_dispatch = compositor_state_arc.clone();
```

#### Option B: Using Smithay (mwm's Approach)

```rust
// With Smithay, display is already in the Data struct
// No need for Arc<Mutex<>> - just use data.display directly
struct Data {
    display: Display<State>,
    state: State,
}
```

**Why Arc<Mutex<>>? (wayland-server only)**
- We need mutable access to get the backend
- Multiple places might need it
- `Arc` for sharing, `Mutex` for safe mutation
- **Smithay**: Display is already in `Data`, no need for Arc/Mutex

### Step 2: Dispatch in the Event Loop

#### Option A: Using wayland-server Directly

```rust
event_loop.run(None, &mut state, |_event| {
    // Dispatch protocol messages (non-blocking)
    let mut display = display_for_dispatch.lock().unwrap();
    let backend = display.backend();
    let mut compositor_state = compositor_state_for_dispatch.lock().unwrap();
    
    // Process all pending messages
    backend.dispatch_all_clients(&mut *compositor_state)
        .expect("Failed to dispatch");
    
    // Send responses to clients
    backend.flush(None).expect("Failed to flush");
}).expect("Event loop failed");
```

#### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::reexports::calloop::{
    generic::Generic,
    Interest, Mode, PostAction,
};
use std::os::unix::prelude::AsRawFd;
use std::os::fd::{OwnedFd, FromRawFd};

// Add Display to event loop (like mwm does)
let poll_fd_raw = display.backend().poll_fd().as_raw_fd();
let owned_fd = unsafe { OwnedFd::from_raw_fd(poll_fd_raw) };

event_loop.handle().insert_source(
    Generic::new(
        owned_fd,
        Interest::READ,
        Mode::Level,
    ),
    |_, _, data| {
        // Dispatch requests received from clients (like mwm does)
        data.display.dispatch_clients(&mut data.state).unwrap();
        Ok(PostAction::Continue)
    },
)?;

// Run the event loop
event_loop.run(None, &mut data, |_| {})?;
```

**What's happening:**
- **wayland-server**: Manual backend access → `dispatch_all_clients()` → `flush()`
- **Smithay**: Register backend as event source → `dispatch_clients()` handles everything
- `dispatch_clients()` / `dispatch_all_clients()`: Process all pending protocol messages
  - Calls your protocol handlers (we'll set these up later)
  - Non-blocking (returns immediately if no messages)
- **wayland-server**: Need to manually `flush()` responses
- **Smithay**: `dispatch_clients()` handles flushing automatically

**Key differences:**
- **wayland-server**: Dispatch in main loop callback, need Arc<Mutex<>> for sharing
- **Smithay**: Register backend as separate event source, simpler `Data` struct
- **Smithay**: `data.display.dispatch_clients()` is cleaner - no manual backend/flush
- **Smithay**: Exactly how mwm does it - more efficient (only dispatches when messages arrive)

### Alternatives for Message Dispatch

#### Option 1: Register Backend Poll FD (More Efficient)

```rust
// Register backend's file descriptor separately
let backend_poll_fd = display.backend().poll_fd();
loop_handle.insert_source(
    Generic::new(backend_poll_fd, Interest::READ, Mode::Level),
    |_event, _metadata, state| -> Result<PostAction, std::io::Error> {
        let mut display = state.display.lock().unwrap();
        let backend = display.backend();
        let mut compositor_state = state.compositor_state.lock().unwrap();
        backend.dispatch_all_clients(&mut *compositor_state)?;
        backend.flush(None)?;
        Ok(PostAction::Continue)
    },
)?;
```

**Pros:**
- Only dispatches when there are messages
- More efficient (doesn't poll unnecessarily)
- Better for performance

**Cons:**
- More complex setup
- Need to manage another source
- More code

**When to use:** When performance matters, production code

**Research:**
- Search: "wayland backend poll_fd"
- Search: "efficient wayland message dispatch"

#### Option 2: Blocking Dispatch (Not Recommended)

```rust
// In a separate thread
loop {
    let mut display = display.lock().unwrap();
    let backend = display.backend();
    backend.dispatch_all_clients(&mut compositor_state).unwrap();
    backend.flush(None).unwrap();
    // This blocks until messages arrive
}
```

**Pros:**
- Simpler code
- No event loop needed

**Cons:**
- Blocks the thread
- Can't handle other events
- Poor performance

**When to use:** Never, only for learning

#### Option 3: Async Dispatch (with Tokio)

```rust
use tokio::task;

// Spawn async task
task::spawn(async {
    loop {
        let mut display = display.lock().await;
        let backend = display.backend();
        backend.dispatch_all_clients(&mut compositor_state).await?;
        backend.flush(None).await?;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
});
```

**Pros:**
- Integrates with async code
- Non-blocking
- Can handle multiple things

**Cons:**
- Requires async runtime
- More complex
- wayland-server might not support async directly

**When to use:** When using Tokio, if wayland-server supports it

**Research:**
- Check if wayland-server has async support
- Search: "async wayland compositor rust"

### Research Areas for Protocol Dispatch

**Learn about:**
- **Wayland Protocol**: How messages are structured
- **Request/Event Model**: How clients and compositors communicate
- **Message Serialization**: How protocol messages are encoded
- **Protocol Handlers**: How to implement protocol interfaces

**Resources:**
- [Wayland Protocol Specification](https://wayland.freedesktop.org/docs/html/)
- [wayland-server Dispatch trait](https://docs.rs/wayland-server/latest/wayland_server/trait.Dispatch.html)
- Search: "wayland protocol tutorial"
- Search: "wayland compositor protocol handlers"
- Search: "wayland message dispatch explained"

---

## Complete Code So Far

Here's what your `src/main.rs` should look like:

### Option A: Using wayland-server Directly

```rust
use wayland_server::{Display, DisplayHandle, ListeningSocket};
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex};
use calloop::{EventLoop, PostAction, Mode, Interest};
use calloop::generic::Generic;
mod setup_tracing;
use crate::setup_tracing::setup_tracing;

#[derive(Debug)]
struct CompositorState {
    // Your compositor state (windows, workspaces, etc.)
}

#[derive(Debug)]
struct State {
    socket: Arc<ListeningSocket>,
    display_handle: DisplayHandle,
    compositor_state: Arc<Mutex<CompositorState>>,
}

fn main() {
    // Setup logging
    setup_tracing();
    tracing::info!("Starting the MATTLAND Rust compositor!");

    // Create display (you ARE the server)
    let display: Display<CompositorState> = Display::new()
        .expect("Failed to create display");
    let display_handle = display.handle();
    tracing::debug!("Display created");

    // Create socket (where clients connect)
    let socket = ListeningSocket::bind_auto("wayland", 0..9)
        .expect("Failed to create socket");
    let socket_name = socket.socket_name()
        .expect("Socket has no name")
        .to_string_lossy()
        .to_string();
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    tracing::info!("Socket created: {}", socket_name);

    // Wrap in Arc for sharing (like mwm does)
    let socket_arc = Arc::new(socket);
    let socket_fd = socket_arc.as_fd();
    let display_arc = Arc::new(Mutex::new(display));
    let compositor_state_arc = Arc::new(Mutex::new(CompositorState {}));

    // Create state
    let mut state = State {
        socket: socket_arc.clone(),
        display_handle: display_handle.clone(),
        compositor_state: compositor_state_arc.clone(),
    };

    // Create event loop
    let mut event_loop: EventLoop<State> = EventLoop::try_new()
        .expect("Failed to create event loop");
    let loop_handle = event_loop.handle();

    // Register socket for new client connections
    loop_handle.insert_source(
        Generic::new(socket_fd, Interest::READ, Mode::Level),
        |_event, _metadata, state| -> Result<PostAction, std::io::Error> {
            match state.socket.accept() {
                Ok(Some(stream)) => {
                    tracing::info!("New client connected");
                    let mut handle = state.display_handle.clone();
                    handle.insert_client(stream, Arc::new(()))
                        .expect("Failed to add client");
                    tracing::info!("Client added to display");
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("Failed to accept client: {}", e);
                }
            }
            Ok(PostAction::Continue)
        },
    ).expect("Failed to register socket");

    // Clone for dispatch callback
    let display_for_dispatch = display_arc.clone();
    let compositor_state_for_dispatch = compositor_state_arc.clone();

    // Run event loop
    tracing::info!("Starting event loop...");
    event_loop.run(None, &mut state, |_event| {
        // Dispatch protocol messages (like mwm processes events)
        let mut display = display_for_dispatch.lock().unwrap();
        let backend = display.backend();
        let mut compositor_state = compositor_state_for_dispatch.lock().unwrap();
        backend.dispatch_all_clients(&mut *compositor_state)
            .expect("Failed to dispatch");
        backend.flush(None).expect("Failed to flush");
    }).expect("Event loop failed");
}
```

### Option B: Using Smithay (mwm's Approach)

```rust
use smithay::{
    reexports::{
        calloop::{
            generic::Generic,
            EventLoop, Interest, Mode, PostAction,
        },
        wayland_server::Display,
    },
    wayland::socket::ListeningSocketSource,
};
use std::os::unix::prelude::AsRawFd;
use std::os::fd::{OwnedFd, FromRawFd};
use std::sync::Arc;

mod setup_tracing;
use crate::setup_tracing::setup_tracing;

#[derive(Debug)]
struct State {
    // Your compositor's state will go here
    // (windows, workspaces, etc.)
}

// Data struct for the event loop (like mwm's data::Data)
struct Data {
    display: Display<State>,
    state: State,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_tracing();
    tracing::info!("Starting the MATTLAND Rust compositor!");

    // Create the event loop with Data type (like mwm does)
    let mut event_loop: EventLoop<Data> = EventLoop::try_new()?;

    // Create the display (like mwm does)
    let mut display: Display<State> = Display::new()?;
    tracing::debug!("Display created!");

    // Create the socket (like mwm does)
    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_os_string();
    tracing::info!("Socket created: {:?}", socket_name);

    // Add Wayland socket to event loop (like mwm does)
    event_loop
        .handle()
        .insert_source(socket, |stream, _, data| {
            // Insert a new client into Display (like mwm does)
            data.display
                .handle()
                .insert_client(stream, Arc::new(()))
                .unwrap();
            tracing::info!("New client connected");
        })?;

    // Add Display to event loop (like mwm does)
    let poll_fd_raw = display.backend().poll_fd().as_raw_fd();
    let owned_fd = unsafe { OwnedFd::from_raw_fd(poll_fd_raw) };
    
    event_loop.handle().insert_source(
        Generic::new(
            owned_fd,
            Interest::READ,
            Mode::Level,
        ),
        |_, _, data| {
            // Dispatch requests received from clients (like mwm does)
            data.display.dispatch_clients(&mut data.state).unwrap();
            Ok(PostAction::Continue)
        },
    )?;

    // Create the state
    let state = State {};

    // Create the data struct (like mwm does)
    let mut data = Data { state, display };

    // Set the environment variable (like mwm does)
    std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    tracing::info!("WAYLAND_DISPLAY set to: {:?}", socket_name);

    // Run the event loop (like mwm does)
    tracing::info!("Starting event loop...");
    event_loop.run(None, &mut data, |_| {})?;

    Ok(())
}
```

**Key differences:**
- **wayland-server**: More boilerplate with Arc<Mutex<>>, manual socket handling
- **Smithay**: Simpler `Data` struct, `ListeningSocketSource` handles socket automatically
- **Smithay**: Cleaner API - `data.display.dispatch_clients()` vs manual backend/flush
- **Smithay**: Exactly how mwm does it - recommended approach!

---

## What's Next?

You now have:
- ✅ Display created
- ✅ Socket created and bound
- ✅ Event loop running
- ✅ Accepting new clients
- ✅ Processing protocol messages

**Next steps:**
1. **Register Wayland Globals** - Clients need to discover what you support
   - `wl_compositor` - For creating surfaces (windows)
   - `wl_seat` - For input (keyboard, mouse)
   - `wl_output` - For displays
   - `wl_shm` - For shared memory buffers
   - `xdg_wm_base` - For window management

2. **Implement Protocol Handlers** - Handle client requests
   - When client creates a surface (like `on_map_request` in mwm)
   - When client requests input (like `on_key_press` in mwm)

3. **Add Window Management** - Like mwm's tiling, workspaces, etc.

**Continue to GUIDE_2.md** for the next steps on registering Wayland protocol globals.

---

## Key Takeaways

1. **You ARE the server** - Unlike X11, you create the display
2. **Socket = Connection point** - Clients connect via Unix socket
3. **Event loop = Heart** - Processes everything
4. **Arc<Mutex<>> = Sharing** - Rust's way to share mutable data safely (wayland-server approach)
5. **Smithay simplifies things** - Less boilerplate, cleaner API, exactly like mwm
6. **Same pattern as mwm** - Both are Wayland compositors, just different levels of abstraction

**Choose your approach:**
- **wayland-server (Option A)**: More control, understand everything, more boilerplate
- **Smithay (Option B)**: Cleaner code, less boilerplate, exactly like mwm - **recommended!**

The complexity comes from Rust's ownership rules, but both approaches work. Smithay (like mwm uses) is generally easier and cleaner for building compositors.

---

## General Research Areas and Learning Paths

### Core Concepts to Master

1. **Rust Ownership and Borrowing**
   - The Book: [Ownership](https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html)
   - The Book: [References and Borrowing](https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html)
   - Practice: Build small programs with shared data

2. **Concurrency in Rust**
   - The Book: [Concurrency](https://doc.rust-lang.org/book/ch16-00-concurrency.html)
   - Learn: Arc, Mutex, channels, Send, Sync
   - Practice: Multi-threaded programs

3. **Wayland Protocol**
   - [Wayland Protocol Spec](https://wayland.freedesktop.org/docs/html/)
   - [Wayland Book](https://wayland-book.com/)
   - Study: How clients and compositors communicate

4. **Unix/Linux System Programming**
   - File descriptors
   - Unix sockets
   - I/O multiplexing (poll, epoll)
   - Process management

5. **Event-Driven Programming**
   - Reactor pattern
   - Callbacks vs async/await
   - Event loops

### Where to Find Examples

1. **Existing Compositors**
   - [Sway](https://github.com/swaywm/sway) - i3-like, uses wlroots
   - [River](https://github.com/riverwm/river) - Dynamic tiling, Rust
   - [Wayfire](https://github.com/WayfireWM/wayfire) - 3D effects
   - [Cage](https://github.com/Hjdskes/cage) - Simple, Rust

2. **Wayland Server Examples**
   - wayland-server examples directory
   - Search GitHub: "rust wayland compositor"
   - Search: "wayland-server example"

3. **Documentation**
   - [wayland-server docs](https://docs.rs/wayland-server/)
   - [calloop docs](https://docs.rs/calloop/)
   - [Wayland Protocol docs](https://wayland.freedesktop.org/docs/html/)

### Debugging Tips

1. **Enable Wayland Debug Logging**
   ```bash
   WAYLAND_DEBUG=1 ./your-compositor
   ```

2. **Check Socket Exists**
   ```bash
   ls -la $XDG_RUNTIME_DIR/wayland-*
   ```

3. **Test with Simple Client**
   ```bash
   WAYLAND_DISPLAY=wayland-0 weston-terminal
   ```

4. **Use strace to See System Calls**
   ```bash
   strace -e trace=network ./your-compositor
   ```

### Common Pitfalls

1. **Forgetting to Keep Socket Alive**
   - Socket must stay in scope
   - Use `Arc` or keep in `State`

2. **Deadlocks with Mutex**
   - Don't lock multiple mutexes in different order
   - Release locks as soon as possible

3. **Not Flushing Messages**
   - Call `flush()` after dispatching
   - Otherwise clients won't get responses

4. **Wrong Event Loop Type**
   - `EventLoop<State>` not `EventLoop<LoopSignal>`
   - State type must match

### Next Steps After This Guide

1. **Register Wayland Globals** (Next chapter)
   - Learn: How to advertise capabilities
   - Research: Wayland registry protocol

2. **Implement Protocol Handlers**
   - Learn: Dispatch trait
   - Research: Wayland protocol requests

3. **Add Input Handling**
   - Learn: libinput, wl_seat
   - Research: Keyboard/mouse events

4. **Add Rendering**
   - Learn: DRM, KMS, EGL
   - Research: GPU rendering

5. **Window Management**
   - Learn: Surface management
   - Research: Tiling algorithms

### Recommended Learning Order

1. **Week 1: Basics**
   - Complete this guide
   - Understand Arc/Mutex
   - Get a compositor running

2. **Week 2: Protocol**
   - Register globals
   - Handle basic protocol requests
   - Accept and communicate with clients

3. **Week 3: Input**
   - Add keyboard support
   - Add mouse support
   - Handle input events

4. **Week 4: Rendering**
   - Learn DRM/KMS basics
   - Render a simple window
   - Display something on screen

5. **Week 5+: Features**
   - Window management
   - Workspaces
   - Your custom features

### Useful Commands

```bash
# Check Wayland socket
ls -la $XDG_RUNTIME_DIR/wayland-*

# Test with a client
WAYLAND_DISPLAY=wayland-0 weston-terminal

# Debug Wayland protocol
WAYLAND_DEBUG=1 ./your-compositor

# Check what's using the display
lsof $XDG_RUNTIME_DIR/wayland-0

# View Wayland protocol docs
cargo doc --open --package wayland-server
```

---

## Summary

This guide covered:
- ✅ Creating a Wayland display
- ✅ Setting up a socket for clients
- ✅ Configuring logging
- ✅ Understanding Arc and Mutex
- ✅ Setting up an event loop
- ✅ Accepting client connections
- ✅ Processing protocol messages

**You now have a working Wayland compositor foundation!**

Next: Register protocol globals so clients can actually use your compositor.


