fn main() {
    // The hearing bridge: compiled with the Visual Studio compiler, no extra tools needed.
    cc::Build::new().file("native/hear_shim.c").include("native").compile("hear_shim");
    println!("cargo:rerun-if-changed=native/hear_shim.c");
    println!("cargo:rerun-if-changed=native/sherpa-c-api.h");
    tauri_build::build()
}
