mod backends;
mod setup;
mod states;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup::select_and_init_backend()
}
