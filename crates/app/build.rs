//! Embeds every file under `web/` in the executable.
use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn collect(dir: &Path, root: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("web/ folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect(&path, root, files);
        } else {
            files.push(path.strip_prefix(root).expect("inside web/").to_string_lossy().replace('\\', "/"));
        }
    }
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("../../web");
    println!("cargo::rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for file in files {
        writeln!(
            code,
            "    (\"/{file}\", include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../web/{file}\"))),"
        )
        .expect("write");
    }
    code.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").expect("out dir")).join("assets.rs"), code).expect("assets.rs");
}
