use std::time::Duration;

use smithay::{
    backend::renderer::{
        damage::OutputDamageTracker,
        element::AsRenderElements,
        gles::GlesRenderer,
    },
    desktop::{space::render_output, Space, Window},
    input::pointer::CursorImageStatus,
    output::Output,
    utils::{Clock, Logical, Monotonic, Point, Scale},
};

use crate::pointer::{PointerElement, PointerRenderElement};

pub fn render_frame(
    backend: &mut smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>,
    output: &Output,
    space: &Space<Window>,
    damage_tracker: &mut OutputDamageTracker,
    start_time: std::time::Instant,
    pointer_element: &mut PointerElement<smithay::backend::renderer::gles::GlesTexture>,
    clock: &Clock<Monotonic>,
    cursor_status: CursorImageStatus,
    pointer_location: Point<f64, Logical>,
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

        render_output::<_, PointerRenderElement<GlesRenderer>, _, _>(
            output,
            renderer,
            &mut framebuffer,
            1.0, // alpha
            age, // buffer age for damage tracking
            [space],
            cursor_elements.as_slice(), // Pass cursor elements here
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

