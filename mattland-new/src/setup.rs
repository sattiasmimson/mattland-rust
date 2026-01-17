use std::env;
use std::time::{Duration, Instant};
use tracing_subscriber::{EnvFilter, fmt};

pub fn setup_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| {
            let mut filter = EnvFilter::new("warn");
            if let Ok(directive) = "mattland_new=info".parse() {
                filter = filter.add_directive(directive);
            }
            filter
        });
    
    let subscriber = fmt()
        .with_env_filter(filter)
        .with_target(false)
        .finish();
    
    let _ = tracing::subscriber::set_global_default(subscriber);
}

pub fn select_and_init_backend() -> Result<(), Box<dyn std::error::Error>> {
    match env::var("MATTLAND_BACKEND") {
        Ok(backend) => match backend.as_str() {
            "udev" => {
                crate::backends::udev::init_udev()
            }
            "winit" => {
                setup_tracing();
                tracing::info!("Using winit backend (nested mode)");
                crate::backends::winit::init_winit()
            }
            _ => {
                eprintln!("Unknown backend: {}. Use 'udev' or 'winit'", backend);
                Err("Invalid backend".into())
            }
        }
        Err(_) => {
            if env::var("WAYLAND_DISPLAY").is_ok() || env::var("DISPLAY").is_ok() {
                setup_tracing();
                tracing::info!("Auto-detected nested mode, using winit backend");
                crate::backends::winit::init_winit()
            } else {
                crate::backends::udev::init_udev()
            }
        }
    }
}

pub fn update_fps(frame_count: &mut u32, last_fps_log: &mut Instant) {
    *frame_count += 1;
    let elapsed = last_fps_log.elapsed();
    if elapsed >= Duration::from_secs(1) {
        let fps = *frame_count as f64 / elapsed.as_secs_f64();
        tracing::info!("FPS: {:.1}", fps);
        *frame_count = 0;
        *last_fps_log = Instant::now();
    }
}