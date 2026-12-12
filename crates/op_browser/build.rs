fn main() {
    // The smoke path and the site probe navigate on the executable's main
    // thread. Debug interpreter frames are larger than optimized ones. Reserve
    // address space on Windows without committing the full stack up front.
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("PROFILE").as_deref() != Ok("debug")
        || std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
    {
        return;
    }
    let stack = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        "/STACK:16777216"
    } else {
        "-Wl,--stack,16777216"
    };
    for binary in ["op_browser", "live_site_probe"] {
        println!("cargo:rustc-link-arg-bin={binary}={stack}");
    }
}
