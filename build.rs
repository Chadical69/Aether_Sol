fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // The NDK's static linker script includes both libc++ and the ABI runtime Oboe needs.
        println!("cargo:rustc-link-arg-cdylib=-l:libc++.a");
        println!("cargo:rustc-link-arg-cdylib=-Wl,--no-undefined");
    }
    tauri_build::build();
}

