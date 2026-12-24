//! What is asked of the linker, as for the client itself (app/build.rs): nothing calls into this program.
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "macos") {
        println!("cargo::rustc-link-arg-bins=-Wl,-no_exported_symbols");
    }
}
