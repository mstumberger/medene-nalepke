//! Ikona v datoteki .exe. Brez prevajalnika virov (windres ali rc.exe) se program vseeno prevede.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(e) = embed_resource::compile("assets/icon.rc", embed_resource::NONE).manifest_optional() {
        println!("cargo:warning=Program bo brez ikone: {e}");
    }
}
