//! Incrusta el icono en el .exe con windres, que viene con MinGW.
use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=recursos");
    let obj = format!("{}/icono.o", env::var("OUT_DIR").unwrap());
    let r = Command::new("windres").args(["recursos/captura.rc", "-O", "coff", "-o", &obj]).status();
    assert!(r.is_ok_and(|s| s.success()), "windres falló: ¿está MinGW en el PATH?");
    println!("cargo:rustc-link-arg-bins={obj}");
}
