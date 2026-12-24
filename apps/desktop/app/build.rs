//! The program's icon and name on Windows, which reads them from the program itself. What the program declares to the
//! system, such as how it scales, comes with GPUI. And what is asked of the linker, for a small program.
fn main() {
    links();
    println!("cargo::rerun-if-changed=icons/open-workspace.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("icons/open-workspace.ico")
        .set("ProductName", "Open Workspace")
        .set("FileDescription", "Open Workspace")
        .compile()
        .expect("the program's resources");
}

/// Nothing loads the client to call what is in it, so it names nothing to others. Functions that are the same to the
/// last byte, of which code for many types has thousands, are there once: Microsoft's linker does so by itself.
fn links() {
    let is = |name: &str, what: &str| std::env::var(name).is_ok_and(|value| value == what);
    let released = is("PROFILE", "release");
    if is("CARGO_CFG_TARGET_OS", "macos") {
        println!("cargo::rustc-link-arg-bins=-Wl,-no_exported_symbols");
    }
    // Where Rust links with its own linker, which is on this one of Linux's systems.
    if released && is("CARGO_CFG_TARGET_OS", "linux") && is("CARGO_CFG_TARGET_ARCH", "x86_64") {
        println!("cargo::rustc-link-arg-bins=-Wl,--icf=all");
    }
    // Where every function is, for the names that scripts/desktop-package.ts keeps.
    println!("cargo::rerun-if-env-changed=OWS_MAP");
    if let Ok(map) = std::env::var("OWS_MAP") {
        println!("cargo::rustc-link-arg-bins=/MAP:{map}");
    }
}
