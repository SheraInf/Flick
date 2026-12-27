use std::{env, path::PathBuf, process::Command};
fn main() {
    for f in ["Flick.rc", "../src/app.manifest", "../src/Assets/Flick.ico"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("flick.o");
    let status = Command::new("windres")
        .args(["-i", "Flick.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .expect("windres");
    assert!(status.success());
    println!("cargo:rustc-link-arg={}", obj.display());
}
