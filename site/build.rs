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
        // картинки темы: <тема>/картинки/<код>.svg (+ <код>.txt — подпись), root.svg — для корня
        let mut pics = Vec::new();
        let pdir = d.join("картинки");
        if pdir.is_dir() {
            println!("cargo:rerun-if-changed={}", pdir.display());
            let mut files: Vec<PathBuf> = fs::read_dir(&pdir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "svg"))
                .collect();
            files.sort();
            for p in files {
                println!("cargo:rerun-if-changed={}", p.display());
                let stem = p.file_stem().unwrap().to_string_lossy().to_string();
                let code = if stem == "root" { String::new() } else { stem.clone() };
                let alt = fs::read_to_string(p.with_extension("txt")).unwrap_or_default();
                pics.push(format!("\"{}\":{{\"file\":\"{}\",\"alt\":\"{}\"}}", esc(&code), esc(&stem), esc(alt.trim())));
            }
        }
        parts.push(format!("{{\"folder\":\"{}\",\"data\":{},\"pics\":{{{}}}}}", esc(&name), raw, pics.join(",")));
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("topics.json");
    fs::write(out, format!("[{}]", parts.join(","))).unwrap();
}
