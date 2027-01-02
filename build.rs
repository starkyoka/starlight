//! Puts the star icon in starlight.exe, so Explorer and the taskbar show it.
fn main() {
    println!("cargo:rerun-if-changed=assets/starlight.res");
    // Microsoft's linker and LLVM's both take the .res file as it is.
    let is = |key: &str, want: &str| std::env::var(key).as_deref() == Ok(want);
    if is("CARGO_CFG_TARGET_ENV", "msvc") || is("CARGO_CFG_TARGET_ABI", "llvm") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={dir}/assets/starlight.res");
    }
}
