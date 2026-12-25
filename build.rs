use std::process::Command;

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
    let src = std::path::Path::new("src/c_bridge.c");
    let obj = std::path::Path::new(&out_dir).join("c_bridge.o");
    let status = Command::new("cc")
        .args(["-O2", "-Wall", "-fPIC", "-c", src.to_str().unwrap(), "-o", obj.to_str().unwrap()])
        .status()
        .expect("cc invocation failed");
    if !status.success() {
        panic!("cc failed to compile src/c_bridge.c");
    }
    let archive = std::path::Path::new(&out_dir).join("libcb.a");
    let ar_status = Command::new("ar")
        .args(["rcs", archive.to_str().unwrap(), obj.to_str().unwrap()])
        .status()
        .expect("ar invocation failed");
    if !ar_status.success() {
        panic!("ar failed to archive src/c_bridge.c");
    }
    println!("cargo:rustc-link-search=native={}", out_dir);
    println!("cargo:rustc-link-lib=cb");
    println!("cargo:rustc-link-lib=cupsimage");
    println!("cargo:rustc-link-lib=jbig");
    println!("cargo:rerun-if-changed=src/c_bridge.c");
    println!("cargo:rerun-if-changed=build.rs");
}
