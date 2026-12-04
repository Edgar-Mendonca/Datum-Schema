fn main() {
    // Windows gives a program's main thread 1 MB of stack (Linux 8 MB), and running out ends the app
    // at once. The window's quick commands run on that thread: reserve 16 MB (used only as needed).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:16777216");
    }
    tauri_build::build()
}
