// The app's Rust calls the plugin through its handle; the page only listens
// for a tapped notification (`tapped`).
const COMMANDS: &[&str] = &["register_listener", "remove_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).ios_path("ios").build();
}
