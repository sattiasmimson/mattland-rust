# Tiling Window Layouts Guide

This guide covers implementing various tiling window layouts for your Smithay compositor. Tiling layouts automatically arrange windows to maximize screen space usage.

## Table of Contents

1. [Understanding Tiling Layouts](#understanding-tiling-layouts)
2. [Basic Implementation Structure](#basic-implementation-structure)
3. [Layout 1: Master-Stack](#layout-1-master-stack)
4. [Layout 2: Vertical](#layout-2-vertical)
5. [Layout 3: Horizontal](#layout-3-horizontal)
6. [Layout 4: Monocle](#layout-4-monocle)
7. [Layout 5: Grid](#layout-5-grid)
8. [Layout 6: Fibonacci](#layout-6-fibonacci)
9. [Layout 7: Spiral](#layout-7-spiral)
10. [Layout 8: Dwindle](#layout-8-dwindle)
11. [Adding Layout Switching](#adding-layout-switching)
12. [Advanced: Dynamic Master Ratio](#advanced-dynamic-master-ratio)

---

## Understanding Tiling Layouts

**What is tiling?**
Tiling automatically arranges windows without overlap, maximizing screen usage. Unlike floating windows, tiled windows fill the available space.

**Key Concepts:**
- **Output Geometry**: The screen size and position
- **Gap**: Space between windows (for visual separation)
- **Configure Events**: Tell clients what size they should be
- **Space Mapping**: Position windows in the compositor's space

**How Tiling Works:**
1. Get output dimensions (screen size)
2. Calculate positions and sizes for all windows
3. Send configure events to clients
4. Reposition windows in the space

---

## Basic Implementation Structure

All layouts follow this pattern:

```rust
/// Window tiling layout mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingLayout {
    MasterStack,
    Vertical,
    Horizontal,
    Monocle,
    Grid,
    Fibonacci,
    Spiral,
    Dwindle,
}

impl State {
    pub fn refresh_geometry(&mut self) {
        let space = &mut self.space;
        
        // Get output
        let output = space.outputs().next().cloned()?;
        let output_geometry = space.output_geometry(&output)?;
        let output_width = output_geometry.size.w;
        let output_height = output_geometry.size.h;
        let gap = 6;
        
        // Collect windows
        let windows: Vec<_> = space.elements().cloned().collect();
        let mut resizes = vec![];
        
        // Calculate layout
        match self.tiling_layout {
            TilingLayout::MasterStack => {
                Self::calculate_master_stack_layout(/* ... */);
            }
            // ... other layouts
        }
        
        // Apply changes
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
}
```

---

## Layout 1: Master-Stack

**Description:** First window takes left half (master), remaining windows stack on right.

**Visualization:**
```
┌─────────────┬─────────┐
│             │ Window 2 │
│   Master    ├─────────┤
│   Window    │ Window 3 │
│             ├─────────┤
│             │ Window 4 │
└─────────────┴─────────┘
```

**Implementation:**
```rust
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
            width /= 2; // Split screen in half
        }

        if i > 0 {
            // Stack window (not master)
            height /= elements_count - 1; // Divide height among stack
            x += width + gap; // Position on right side
            y += height * (i as i32 - 1); // Stack vertically
        }

        // Add gaps between stack windows
        if i > 1 {
            height -= gap;
            y += gap;
        }

        resizes.push((window.clone(), (width, height), (x, y)));
    }
}
```

**Use Case:** Great for coding (editor on left, terminals/docs on right)

---

## Layout 2: Vertical

**Description:** All windows stacked vertically with equal width.

**Visualization:**
```
┌─────────────────────┐
│      Window 1       │
├─────────────────────┤
│      Window 2       │
├─────────────────────┤
│      Window 3       │
├─────────────────────┤
│      Window 4       │
└─────────────────────┘
```

**Implementation:**
```rust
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
            y += gap * i as i32; // Accumulate gaps
        }

        let mut height = height_per_window;
        if i == (elements_count - 1) as usize {
            // Last window uses remaining space
            height = output_height - gap - y;
        } else {
            height -= gap;
        }

        resizes.push((window.clone(), (width, height), (x, y)));
    }
}
```

**Use Case:** Perfect for terminals, logs, or any vertical content

---

## Layout 3: Horizontal

**Description:** All windows arranged horizontally with equal height.

**Visualization:**
```
┌──────┬──────┬──────┬──────┐
│ Win1 │ Win2 │ Win3 │ Win4 │
│      │      │      │      │
│      │      │      │      │
└──────┴──────┴──────┴──────┘
```

**Implementation:**
```rust
fn calculate_horizontal_layout(
    windows: &[Window],
    elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    let height = output_height - gap * 2;
    let width_per_window = (output_width - gap * 2) / elements_count;

    for (i, window) in windows.iter().enumerate() {
        let mut x = gap + (width_per_window * i as i32);
        let y = gap;

        if i > 0 {
            x += gap * i as i32; // Accumulate gaps
        }

        let mut width = width_per_window;
        if i == (elements_count - 1) as usize {
            // Last window uses remaining space
            width = output_width - gap - x;
        } else {
            width -= gap;
        }

        resizes.push((window.clone(), (width, height), (x, y)));
    }
}
```

**Use Case:** Good for side-by-side comparison or wide content

---

## Layout 4: Monocle

**Description:** Only one window visible at a time, full screen.

**Visualization:**
```
┌─────────────────────┐
│                     │
│    Active Window    │
│                     │
│                     │
└─────────────────────┘
```

**Implementation:**
```rust
fn calculate_monocle_layout(
    windows: &[Window],
    _elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    let width = output_width - gap * 2;
    let height = output_height - gap * 2;
    let x = gap;
    let y = gap;

    // Only show the first window (or active window)
    if let Some(window) = windows.first() {
        resizes.push((window.clone(), (width, height), (x, y)));
    }

    // Hide other windows by positioning them off-screen
    for window in windows.iter().skip(1) {
        resizes.push((window.clone(), (width, height), (-10000, -10000)));
    }
}
```

**Use Case:** Focus mode, presentations, or when you want distraction-free viewing

**Note:** You'll need to track the active window index to switch between windows.

---

## Layout 5: Grid

**Description:** Windows arranged in a grid (rows × columns).

**Visualization (2×2 grid):**
```
┌──────────┬──────────┐
│ Window 1 │ Window 2 │
├──────────┼──────────┤
│ Window 3 │ Window 4 │
└──────────┴──────────┘
```

**Implementation:**
```rust
fn calculate_grid_layout(
    windows: &[Window],
    elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    // Calculate grid dimensions (aim for square-ish grid)
    let cols = (elements_count as f64).sqrt().ceil() as i32;
    let rows = (elements_count + cols - 1) / cols; // Ceiling division

    let cell_width = (output_width - gap * 2 - gap * (cols - 1)) / cols;
    let cell_height = (output_height - gap * 2 - gap * (rows - 1)) / rows;

    for (i, window) in windows.iter().enumerate() {
        let col = i as i32 % cols;
        let row = i as i32 / cols;

        let x = gap + col * (cell_width + gap);
        let y = gap + row * (cell_height + gap);

        resizes.push((window.clone(), (cell_width, cell_height), (x, y)));
    }
}
```

**Use Case:** When you have many windows and want organized arrangement

---

## Layout 6: Fibonacci

**Description:** Windows arranged using Fibonacci spiral pattern (golden ratio).

**Visualization:**
```
┌──────────┬──────┐
│          │ Win2 │
│  Win1    ├──────┤
│          │ Win3 │
│          │      │
└──────────┴──────┘
```

**Implementation:**
```rust
fn calculate_fibonacci_layout(
    windows: &[Window],
    elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    if windows.is_empty() {
        return;
    }

    // First window takes most of the space
    let master_ratio = 0.618; // Golden ratio
    let master_width = ((output_width - gap * 2) as f64 * master_ratio) as i32;
    let stack_width = output_width - gap * 2 - master_width - gap;

    // Master window
    let master = &windows[0];
    resizes.push((
        master.clone(),
        (master_width, output_height - gap * 2),
        (gap, gap),
    ));

    // Stack windows
    if windows.len() > 1 {
        let stack_height = (output_height - gap * 2 - gap * (windows.len() as i32 - 2)) 
            / (windows.len() as i32 - 1);

        for (i, window) in windows.iter().skip(1).enumerate() {
            let y = gap + i as i32 * (stack_height + gap);
            resizes.push((
                window.clone(),
                (stack_width, stack_height),
                (gap + master_width + gap, y),
            ));
        }
    }
}
```

**Use Case:** Aesthetic layout based on golden ratio, similar to master-stack but with different ratio

---

## Layout 7: Spiral

**Description:** Windows arranged in a spiral pattern, each window smaller than the last.

**Visualization:**
```
┌──────────────┐
│              │
│   ┌──────┐   │
│   │ Win2 │   │
│   └──────┘   │
│              │
│   Win1       │
└──────────────┘
```

**Implementation:**
```rust
fn calculate_spiral_layout(
    windows: &[Window],
    elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    if windows.is_empty() {
        return;
    }

    let mut remaining_width = output_width - gap * 2;
    let mut remaining_height = output_height - gap * 2;
    let mut x = gap;
    let mut y = gap;
    let mut direction = 0; // 0: right, 1: down, 2: left, 3: up

    for (i, window) in windows.iter().enumerate() {
        let shrink_factor = 0.7; // Each window is 70% of previous
        let width = (remaining_width as f64 * shrink_factor) as i32;
        let height = (remaining_height as f64 * shrink_factor) as i32;

        match direction {
            0 => {
                // Right
                resizes.push((window.clone(), (width, remaining_height), (x, y)));
                x += width + gap;
                remaining_width -= width + gap;
            }
            1 => {
                // Down
                resizes.push((window.clone(), (remaining_width, height), (x, y)));
                y += height + gap;
                remaining_height -= height + gap;
            }
            2 => {
                // Left
                x += remaining_width - width;
                resizes.push((window.clone(), (width, remaining_height), (x, y)));
                remaining_width -= width + gap;
            }
            3 => {
                // Up
                y += remaining_height - height;
                resizes.push((window.clone(), (remaining_width, height), (x, y)));
                remaining_height -= height + gap;
            }
            _ => {}
        }

        direction = (direction + 1) % 4;
    }
}
```

**Use Case:** Creative layout, good for showcasing multiple windows with focus on first

---

## Layout 8: Dwindle

**Description:** Similar to spiral but with a more structured approach, windows get smaller in a pattern.

**Visualization:**
```
┌──────────┬──────┐
│          │ Win2 │
│  Win1    ├──────┤
│          │ Win3 │
│          │      │
└──────────┴──────┘
```

**Implementation:**
```rust
fn calculate_dwindle_layout(
    windows: &[Window],
    elements_count: i32,
    output_width: i32,
    output_height: i32,
    gap: i32,
    resizes: &mut Vec<(Window, (i32, i32), (i32, i32))>,
) {
    if windows.is_empty() {
        return;
    }

    // First window takes left side
    let master_width = (output_width - gap * 2) / 2;
    let stack_width = output_width - gap * 2 - master_width - gap;

    // Master window
    resizes.push((
        windows[0].clone(),
        (master_width, output_height - gap * 2),
        (gap, gap),
    ));

    // Stack windows on right, each getting smaller
    if windows.len() > 1 {
        let mut remaining_height = output_height - gap * 2;
        let mut y = gap;

        for (i, window) in windows.iter().skip(1).enumerate() {
            let shrink = 0.5_f64.powi(i as i32 + 1); // Each window is half the height of previous
            let height = (remaining_height as f64 * shrink) as i32;
            
            resizes.push((
                window.clone(),
                (stack_width, height),
                (gap + master_width + gap, y),
            ));

            y += height + gap;
            remaining_height -= height + gap;
        }
    }
}
```

**Use Case:** Similar to master-stack but with decreasing window sizes

---

## Adding Layout Switching

### Update the Enum

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilingLayout {
    MasterStack,
    Vertical,
    Horizontal,
    Monocle,
    Grid,
    Fibonacci,
    Spiral,
    Dwindle,
}
```

### Update refresh_geometry

```rust
match self.tiling_layout {
    TilingLayout::MasterStack => {
        Self::calculate_master_stack_layout(/* ... */);
    }
    TilingLayout::Vertical => {
        Self::calculate_vertical_layout(/* ... */);
    }
    TilingLayout::Horizontal => {
        Self::calculate_horizontal_layout(/* ... */);
    }
    TilingLayout::Monocle => {
        Self::calculate_monocle_layout(/* ... */);
    }
    TilingLayout::Grid => {
        Self::calculate_grid_layout(/* ... */);
    }
    TilingLayout::Fibonacci => {
        Self::calculate_fibonacci_layout(/* ... */);
    }
    TilingLayout::Spiral => {
        Self::calculate_spiral_layout(/* ... */);
    }
    TilingLayout::Dwindle => {
        Self::calculate_dwindle_layout(/* ... */);
    }
}
```

### Add Keyboard Shortcuts

In `src/input.rs`:

```rust
// Add keys for each layout
else if sym == keysyms::KEY_1.into() {
    FilterResult::Intercept(10) // Master-stack
} else if sym == keysyms::KEY_2.into() {
    FilterResult::Intercept(11) // Vertical
} else if sym == keysyms::KEY_3.into() {
    FilterResult::Intercept(12) // Horizontal
} else if sym == keysyms::KEY_4.into() {
    FilterResult::Intercept(13) // Monocle
} else if sym == keysyms::KEY_5.into() {
    FilterResult::Intercept(14) // Grid
} else if sym == keysyms::KEY_6.into() {
    FilterResult::Intercept(15) // Fibonacci
} else if sym == keysyms::KEY_7.into() {
    FilterResult::Intercept(16) // Spiral
} else if sym == keysyms::KEY_8.into() {
    FilterResult::Intercept(17) // Dwindle
}

// Handle actions
Some(10) => state.set_tiling_layout(TilingLayout::MasterStack),
Some(11) => state.set_tiling_layout(TilingLayout::Vertical),
Some(12) => state.set_tiling_layout(TilingLayout::Horizontal),
Some(13) => state.set_tiling_layout(TilingLayout::Monocle),
Some(14) => state.set_tiling_layout(TilingLayout::Grid),
Some(15) => state.set_tiling_layout(TilingLayout::Fibonacci),
Some(16) => state.set_tiling_layout(TilingLayout::Spiral),
Some(17) => state.set_tiling_layout(TilingLayout::Dwindle),
```

---

## Advanced: Dynamic Master Ratio

For master-stack and similar layouts, you can make the master window size configurable:

```rust
pub struct State {
    // ... existing fields ...
    pub master_ratio: f64, // 0.0 to 1.0, default 0.5 (50%)
}

impl State {
    fn calculate_master_stack_layout(/* ... */) {
        // Use self.master_ratio instead of fixed 0.5
        let master_width = ((output_width - gap * 2) as f64 * self.master_ratio) as i32;
        // ...
    }
}
```

Add keyboard shortcuts to adjust:
- `Mod + H`: Increase master ratio
- `Mod + L`: Decrease master ratio

---

## Summary

You now have 8 different tiling layouts:

1. **Master-Stack**: Classic dwm-style layout
2. **Vertical**: All windows stacked vertically
3. **Horizontal**: All windows side-by-side
4. **Monocle**: One window at a time
5. **Grid**: Organized grid arrangement
6. **Fibonacci**: Golden ratio based
7. **Spiral**: Creative spiral pattern
8. **Dwindle**: Decreasing window sizes

**Tips:**
- Start with master-stack and vertical (most common)
- Add layouts incrementally
- Test with different numbers of windows
- Adjust gaps to your preference
- Consider adding layout-specific configurations

**Next Steps:**
- Add window focus tracking for monocle
- Implement layout-specific keyboard shortcuts
- Add visual indicators for active layout
- Save layout preference to config file

Happy tiling! 🎉










