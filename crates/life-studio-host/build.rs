use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=LIFE_STUDIO_DIST");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR must be defined"))
        .join("embedded_assets.rs");
    let Some(root) = env::var_os("LIFE_STUDIO_DIST").map(PathBuf::from) else {
        fs::write(output, "static EMBEDDED_ASSETS: &[EmbeddedAsset] = &[];\n")
            .expect("fallback asset table should be writable");
        return;
    };

    let root = root
        .canonicalize()
        .expect("LIFE_STUDIO_DIST must point to a built studio directory");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files);
    files.sort();

    let mut generated = String::from("static EMBEDDED_ASSETS: &[EmbeddedAsset] = &[\n");
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .expect("collected assets must remain below their root")
            .to_string_lossy()
            .replace('\\', "/");
        generated.push_str(&format!(
            "    EmbeddedAsset {{ path: \"/{relative}\", bytes: include_bytes!(r#\"{}\"#) }},\n",
            file.display()
        ));
    }
    generated.push_str("];\n");
    fs::write(output, generated).expect("embedded asset table should be writable");
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("studio asset directory should be readable") {
        let entry = entry.expect("studio asset entry should be readable");
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, files);
        } else if path.is_file() {
            assert!(path.starts_with(root), "asset escaped its source root");
            files.push(path);
        }
    }
}
