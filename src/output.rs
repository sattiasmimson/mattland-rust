use smithay::{
    backend::winit::WinitGraphicsBackend,
    backend::renderer::gles::GlesRenderer,
    output::{Mode, Output},
};

pub fn update_output_size_if_needed(
    backend: &WinitGraphicsBackend<GlesRenderer>,
    output: &Output,
) {
    let current_size = backend.window_size();
    let output_mode = output.current_mode();

    if let Some(mode) = output_mode {
        if mode.size != current_size {
            let new_mode = Mode {
                size: current_size,
                refresh: 60_000,
            };
            output.change_current_state(
                Some(new_mode),
                None,
                None,
                None,
            );
            output.set_preferred(new_mode);
            tracing::info!("Output resized to {}x{}", current_size.w, current_size.h);
        }
    }
}

