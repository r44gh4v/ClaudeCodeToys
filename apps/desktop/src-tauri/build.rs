fn main() {
    // Declaring the app's own commands makes them follow the capability file
    // like a plugin's: without this, every window of the app may use them.
    let commands = tauri_build::AppManifest::new().commands(&["cct_call", "cct_stream"]);
    if let Err(error) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)) {
        panic!("{error:#}");
    }
}
