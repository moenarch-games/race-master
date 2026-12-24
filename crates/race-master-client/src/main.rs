//! The native client: `cargo run -p race-master-client --release`.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    race_master_client::run();
}
