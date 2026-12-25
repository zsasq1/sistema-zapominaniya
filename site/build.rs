//! Собирает все темы (подпапки с дерево.json) в один JSON, который вшивается в сайт.
use std::{env, fs, path::PathBuf};

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).parent().unwrap().to_path_buf();
    println!("cargo:rerun-if-changed={}", root.display());
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("дерево.json").is_file())
        .collect();
    dirs.sort();
    let mut parts = Vec::new();
    for d in dirs {
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with('.') || ["tools", "docs", "site"].contains(&name.as_str()) {
            continue;
        }
        let f = d.join("дерево.json");
        println!("cargo:rerun-if-changed={}", f.display());
        let raw = fs::read_to_string(&f).unwrap();
        // фотографии темы: описание — <тема>/картинки/фото.json, файлы — <тема>/картинки/фото/
        let photos = d.join("картинки").join("фото.json");
        println!("cargo:rerun-if-changed={}", photos.display());
        let photos = fs::read_to_string(photos).unwrap_or_else(|_| "{}".into());
        parts.push(format!("{{\"folder\":\"{}\",\"data\":{},\"photos\":{}}}", esc(&name), raw, photos));
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("topics.json");
    fs::write(out, format!("[{}]", parts.join(","))).unwrap();
}
