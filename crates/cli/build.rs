fn main() {
    // Windows gives a program's main thread 1 MB of stack (Linux 8 MB), and running out ends the
    // program at once. Converting a deep PDF runs on it: reserve 16 MB (used only as needed).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:16777216");
    }
}
