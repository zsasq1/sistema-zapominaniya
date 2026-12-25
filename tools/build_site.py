#!/usr/bin/env python3
"""Собирает сайт для GitHub Pages в папку docs/. Сам сайт написан на Rust: папка site/ (Leptos → WebAssembly).

    python3 tools/build_site.py

Шаги:
  1. каждое дерево.json проверяется (tools/verify.py): с ошибками сайт не собирается;
  2. PDF темы пересобираются, если их нет или они старше дерева (tools/make_pdf.py);
  3. `cargo test` в site/: сроки повторений и задания «Учить»; с ошибками сайт не собирается;
     `trunk build --release` в site/: build.rs вшивает все темы в сайт;
  4. результат копируется в docs/, туда же — PDF каждой темы (docs/<slug>/shpargalka.pdf, kartochki.pdf),
     картинки темы (<тема>/картинки/*.svg → docs/<slug>/pics/) и короткий адрес docs/<slug>/ → карта темы (#/<slug>).

Тема с "site": false в дерево.json (например, контрольный пример) на сайт не попадает.

Картинки: <тема>/картинки/<код группы>.svg (root.svg — для «Все термины»), рядом <код>.txt — подпись
для незрячих. Сайт показывает картинку в блоке «Как запомнить» этой группы и в карточках её терминов.
Папка docs/ собирается заново при каждом запуске — руками её не правьте.

Один раз на компьютере:
  rustup target add wasm32-unknown-unknown
  brew install trunk binaryen
  cargo install wasm-bindgen-cli --version 0.2.130 --locked
"""
import os
import re
import shutil
import subprocess
import sys
from html import escape

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402
import verify as V  # noqa: E402

TOOLS = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(TOOLS)
DOCS = os.path.join(ROOT, "docs")
SITE = os.path.join(ROOT, "site")

TR = dict(zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя",
              ["a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
               "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya"]))


def translit_slug(text):
    """Та же транслитерация, что в site/src/main.rs (translit)."""
    s = "".join(TR.get(c, c) for c in text.lower())
    return re.sub(r"[^a-z0-9]+", "-", s).strip("-") or "tema"


def topics():
    out = []
    for name in sorted(os.listdir(ROOT)):
        folder = os.path.join(ROOT, name)
        tree = os.path.join(folder, "дерево.json")
        if name.startswith(".") or name in ("tools", "docs", "site") or not os.path.isfile(tree):
            continue
        out.append((name, folder, tree))
    return out


def ensure_pdfs(folder, tree):
    pdfs = [os.path.join(folder, n) for n in ("шпаргалка.pdf", "карточки.pdf")]
    stale = any(not os.path.exists(p) or os.path.getmtime(p) < os.path.getmtime(tree) for p in pdfs)
    if stale:
        subprocess.run([sys.executable, os.path.join(TOOLS, "make_pdf.py"), tree], check=True)
    return pdfs


def redirect_html(slug, title):
    t = escape(title)
    return (f'<!doctype html><html lang="ru"><head><meta charset="utf-8">'
            f'<meta name="viewport" content="width=device-width, initial-scale=1">'
            f'<title>{t}</title><meta http-equiv="refresh" content="0; url=../#/{slug}">'
            f'<style>body{{font:16px/1.5 system-ui,sans-serif;padding:24px;background:#000;color:#f5f5f7}}a{{color:#3d9bff}}</style>'
            f'</head><body><a href="../#/{slug}">Открыть карту «{t}»</a></body></html>')


def main():
    if not shutil.which("trunk"):
        sys.exit("Нет trunk. Установите инструменты (см. начало tools/build_site.py).")
    items, used = [], set()
    for name, folder, tree in topics():
        data = M.load(tree)
        if data.get("site") is False:
            print(f"тема «{name}» скрыта (\"site\": false) — на сайт не попадает")
            continue
        for e in data["elements"]:
            e["id"] = str(e["id"])
        for form in data.get("trees", {}):
            errors, *_ = V.check_tree(data, form, write=False)
            if errors:
                sys.exit(f"Сайт не собран: в теме «{name}» ({form}) есть ошибки — запустите tools/verify.py.")
        slug = data.get("slug") or translit_slug(name)
        if slug in used:
            sys.exit(f"Две темы с одинаковым адресом «{slug}»: впишите разный \"slug\" в их дерево.json.")
        used.add(slug)
        items.append((name, folder, tree, slug, data.get("title", name)))

    subprocess.run(["cargo", "test", "--quiet"], cwd=SITE, check=True)
    subprocess.run(["trunk", "build", "--release"], cwd=SITE, check=True)
    dist = os.path.join(SITE, "dist")

    if os.path.isdir(DOCS):
        shutil.rmtree(DOCS)
    shutil.copytree(dist, DOCS, ignore=shutil.ignore_patterns(".stage", ".trunk-lock"))
    open(os.path.join(DOCS, ".nojekyll"), "w").close()
    for name, folder, tree, slug, title in items:
        out = os.path.join(DOCS, slug)
        os.makedirs(out)
        cheat, cards_pdf = ensure_pdfs(folder, tree)
        shutil.copyfile(cheat, os.path.join(out, "shpargalka.pdf"))
        shutil.copyfile(cards_pdf, os.path.join(out, "kartochki.pdf"))
        with open(os.path.join(out, "index.html"), "w", encoding="utf-8") as f:
            f.write(redirect_html(slug, title))
        pics = os.path.join(folder, "картинки")
        n = 0
        if os.path.isdir(pics):
            svgs = sorted(f for f in os.listdir(pics) if f.endswith(".svg"))
            if svgs:
                os.makedirs(os.path.join(out, "pics"))
            for f in svgs:
                shutil.copyfile(os.path.join(pics, f), os.path.join(out, "pics", f))
            n = len(svgs)
        print(f"тема «{name}» → #/{slug}  (PDF{f', картинок: {n}' if n else ''}: docs/{slug}/)")
    print(f"Готово: {DOCS}  (тем: {len(items)})")


if __name__ == "__main__":
    main()
