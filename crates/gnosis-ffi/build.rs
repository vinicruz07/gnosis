use std::fs;
use std::path::PathBuf;

fn main() {
    let _ = cxx_build::bridge("src/lib.rs")
        .std("c++17")
        .compile("gnosis-ffi-bridge");

    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let src_include = PathBuf::from(&out_dir).join("cxxbridge").join("include");
        let dst_include = PathBuf::from("..").join("..").join("target").join("cxxbridge");
        let _ = copy_dir_recursive(&src_include, &dst_include);
    }

    println!("cargo:rerun-if-changed=src/lib.rs");
}

fn copy_dir_recursive(src: &PathBuf, dst: &PathBuf) -> std::io::Result<()> {
    if !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            let _ = fs::copy(entry.path(), target);
        }
    }
    Ok(())
}
