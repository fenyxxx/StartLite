use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=startlite.rc");
    println!("cargo:rerun-if-changed=startlite.manifest");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out_dir.join("startlite_res.o");
    let status = Command::new("windres")
        .args([
            "startlite.rc",
            "-O",
            "coff",
            "-o",
            obj.to_str().expect("resource object path"),
        ])
        .status()
        .expect("failed to run windres");
    if !status.success() {
        panic!("windres failed to compile startlite.rc");
    }
    println!("cargo:rustc-link-arg={}", obj.display());
}
