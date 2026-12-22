// Compile the C shim and link against the local llama.cpp build.
//
// The shim isolates llama.h's structs behind a plain C ABI, so Rust never
// mirrors a C struct layout. Paths default to the workspace's tools/ checkout
// and can be overridden with MOSAIC_LLAMA_DIR (the llama.cpp root).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.parent().unwrap().parent().unwrap().to_path_buf();
    let llama_root = std::env::var("MOSAIC_LLAMA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("tools/llama.cpp"));
    let lib_dir = llama_root.join("build/bin");
    let include = llama_root.join("include");
    let ggml_include = llama_root.join("ggml/include");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-env-changed=MOSAIC_LLAMA_DIR");

    let obj = out.join("shim.o");
    let status = Command::new("g++")
        .arg("-O2")
        .arg("-std=c++17")
        .arg("-fPIC")
        .arg("-c")
        .arg("shim.cpp")
        .arg("-I")
        .arg(&include)
        .arg("-I")
        .arg(&ggml_include)
        .arg("-o")
        .arg(&obj)
        .status()
        .expect("run g++");
    assert!(status.success(), "shim.cpp did not compile");

    let archive = out.join("libxenarch_kv_shim.a");
    let status = Command::new("ar")
        .arg("crs")
        .arg(&archive)
        .arg(&obj)
        .status()
        .expect("run ar");
    assert!(status.success(), "ar failed");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=xenarch_kv_shim");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    for lib in ["llama", "ggml", "ggml-base", "ggml-cpu"] {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
    println!("cargo:rustc-link-lib=dylib=stdc++");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
}
