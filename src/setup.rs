use tracing::Level;
use tracing_subscriber::FmtSubscriber;

pub fn setup_tracing() {
    // Set up subscriber that writes to stderr
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::DEBUG) // Use DEBUG for more detailed logs
        .finish();
    tracing::subscriber::set_global_default(subscriber)
        .expect("Failed to set tracing subscriber");
    
    tracing::info!("Logging initialized - redirect stderr to file: 2>/tmp/mattland-rust.log");
    tracing::info!("Or run with: cargo run 2>&1 | tee /tmp/mattland-rust.log");
}