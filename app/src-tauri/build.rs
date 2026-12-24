fn main() {
    // The key that updates must be signed with. Without one, the app is built
    // but never updates itself.
    println!("cargo:rerun-if-env-changed=RELIQUARY_UPDATE_KEY");
    tauri_build::build()
}
