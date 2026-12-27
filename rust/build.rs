use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-env-changed=FLICK_FILE_LIST");
    let manifest = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("installed-files.txt");
    if let Some(path) = env::var_os("FLICK_FILE_LIST") {
        println!("cargo:rerun-if-changed={}", PathBuf::from(&path).display());
        std::fs::copy(path, manifest).expect("read package manifest");
    } else {
        std::fs::write(manifest, "").expect("empty development manifest");
    }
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
