// When the `kv` feature links llama.cpp, the CLI binaries and tests need the
// same runtime search path the KV crate uses for its own targets.
fn main() {
    if std::env::var_os("CARGO_FEATURE_KV").is_none() {
        return;
    }
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.parent().unwrap().parent().unwrap().to_path_buf();
    let llama_root = std::env::var("MOSAIC_LLAMA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| root.join("tools/llama.cpp"));
    let lib_dir = llama_root.join("build/bin");
    println!("cargo:rerun-if-env-changed=MOSAIC_LLAMA_DIR");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
}
