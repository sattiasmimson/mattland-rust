use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, element::surface::WaylandSurfaceRenderElement, gles::GlesRenderer},
        winit::{self, WinitGraphicsBackend},
    },
    desktop::{space::render_output, Space, Window},
    output::{Output, PhysicalProperties, Scale, Subpixel},
    reexports::{
        calloop::{timer::{TimeoutAction, Timer}, EventLoop},
        wayland_server::Display,
    },
    utils::Transform,
};
use std::time::{Duration, Instant};

use crate::backends::modes;
use crate::setup;
use crate::states::State;

// Data for the winit backend
struct Data {
    backend: WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage_tracker: OutputDamageTracker,
    space: Space<Window>,
    frame_count: u32,
    last_fps_log: Instant,
    display: Display<State>,
}

pub fn init_winit() -> Result<(), Box<dyn std::error::Error>> {

    tracing::info!("Initializing winit backend...");

    let display = Display::<State>::new()?;
    let dh = display.handle();

    let compositor_state = smithay::wayland::compositor::CompositorState::new::<State>(&dh);
    let _state = State {
        compositor_state,
    };

    let (backend, winit_loop) = winit::init::<GlesRenderer>()?;
    let size = backend.window_size();
    tracing::info!("Window size: {}x{}", size.w, size.h);
    tracing::info!("Winit backend initialized successfully");

    let output = Output::new(
        "output-winit".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::HorizontalRgb,
            make: "mattland-new".into(),
            model: "Winit".into(),
        },
    );

    let mode = modes::create_mode((size.w, size.h), modes::REFRESH_RATE_60HZ);
    output.change_current_state(Some(mode), Some(Transform::Normal), Some(Scale::Integer(1)), Some((0, 0).into()));
    output.set_preferred(mode);

    let mut space = Space::<Window>::default();
    let damage_tracker = OutputDamageTracker::from_output(&output);
    space.map_output(&output, (0, 0));

    let mut event_loop = EventLoop::<Data>::try_new()?;
    
    event_loop.handle().insert_source(winit_loop, |event, _, data| {
        if let winit::WinitEvent::Resized { size, .. } = event {
            let new_mode = modes::create_mode((size.w, size.h), modes::REFRESH_RATE_60HZ);
            data.output.change_current_state(Some(new_mode), Some(Transform::Normal), Some(Scale::Integer(1)), Some((0, 0).into()));
            data.output.set_preferred(new_mode);
            data.damage_tracker = OutputDamageTracker::from_output(&data.output);
        }
    })?;

    let mut data = Data {
        backend,
        output,
        damage_tracker,
        space,
        frame_count: 0,
        last_fps_log: Instant::now(),
        display,
    };

    event_loop.handle().insert_source(Timer::immediate(), move |_, _, data| {
        {
            let (renderer, mut framebuffer) = data.backend.bind().unwrap();
            render_output::<_, WaylandSurfaceRenderElement<GlesRenderer>, _, _>(
                &data.output,
                renderer,
                &mut framebuffer,
                1.0,
                0,
                [&data.space],
                &[],
                &mut data.damage_tracker,
                [0.3, 0.3, 0.3, 1.0],
            )
            .unwrap();
        }
        data.backend.submit(None).unwrap();

        setup::update_fps(&mut data.frame_count, &mut data.last_fps_log);

        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;

    event_loop.run(None, &mut data, |_| {})?;
    Ok(())
}
