#!/usr/bin/env python3
"""Собирает сайт для GitHub Pages в папку docs/.

    python3 tools/build_site.py

Берёт каждую подпапку темы, где есть проверенное дерево.json, и кладёт в docs/:
  docs/index.html                 — список всех тем;
  docs/<slug>/index.html          — дерево и тренажёр темы (прогресс хранится в браузере);
  docs/<slug>/shpargalka.pdf      — шпаргалка A4;
  docs/<slug>/kartochki.pdf       — двусторонние карточки.
Если PDF нет или они старше дерева, они пересобираются (tools/make_pdf.py).
Папка docs/ собирается заново при каждом запуске — руками её не правьте.
"""
import os
import re
import shutil
import subprocess
import sys
from html import escape

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402
from build_page import render_page  # noqa: E402

TOOLS = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(TOOLS)
DOCS = os.path.join(ROOT, "docs")

TR = dict(zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя",
              ["a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
               "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya"]))


def translit_slug(text):
    s = "".join(TR.get(c, c) for c in text.lower())
    return re.sub(r"[^a-z0-9]+", "-", s).strip("-") or "tema"


def topics():
    out = []
    for name in sorted(os.listdir(ROOT)):
        folder = os.path.join(ROOT, name)
        tree = os.path.join(folder, "дерево.json")
        if name.startswith(".") or name in ("tools", "docs") or not os.path.isfile(tree):
            continue
        out.append((name, folder, tree))
    return out


def ensure_pdfs(folder, tree):
    pdfs = [os.path.join(folder, n) for n in ("шпаргалка.pdf", "карточки.pdf")]
    stale = any(not os.path.exists(p) or os.path.getmtime(p) < os.path.getmtime(tree) for p in pdfs)
    if stale:
        subprocess.run([sys.executable, os.path.join(TOOLS, "make_pdf.py"), tree], check=True)
    return pdfs


def index_html(cards):
    items = []
    for c in cards:
        links = [f'<a class="btn primary" href="{c["slug"]}/">Дерево и тренажёр</a>',
                 f'<a class="btn" href="{c["slug"]}/shpargalka.pdf">Шпаргалка A4</a>',
                 f'<a class="btn" href="{c["slug"]}/kartochki.pdf">Карточки</a>']
        items.append(f'''<article class="topic">
  <h2><a href="{c["slug"]}/">{escape(c["title"])}</a></h2>
  <p class="meta">{c["n"]} {M.plural(c["n"], "термин", "термина", "терминов")} · {c["leaves"]} {M.plural(c["leaves"], "группа", "группы", "групп")} · глубина {c["depth"]}</p>
  <p class="code">{escape(c["code"])}</p>
  {f'<p class="phrase">{escape(c["phrase"])}</p>' if c["phrase"] else ""}
  <div class="links">{"".join(links)}</div>
</article>''')
    empty = '<p class="meta">Тем пока нет.</p>' if not cards else ""
    return f'''<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Деревья запоминания</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Golos+Text:wght@400;500;600&family=JetBrains+Mono:wght@400;600&family=Unbounded:wght@500;700&display=swap">
<style>
/* Одна колонка до 860px: шапка с принципом системы, затем карточки тем. Цвета — окраска гематоксилин–эозин. */
:root {{
  --bg: #f6f4f9; --surface: #ffffff; --ink: #1e1a2b; --muted: #675f7a; --line: #e2dcea;
  --hema: #46368a; --hema-soft: #ebe7f6; --eosin: #c2306a; --eosin-soft: #fbe6ee;
  --f-display: "Unbounded", "Golos Text", system-ui, sans-serif;
  --f-body: "Golos Text", system-ui, -apple-system, "Segoe UI", Arial, sans-serif;
  --f-mono: "JetBrains Mono", ui-monospace, Menlo, monospace;
}}
@media (prefers-color-scheme: dark) {{
  :root {{ --bg: #14111b; --surface: #1d1928; --ink: #ece8f5; --muted: #a69cba; --line: #342c45;
    --hema: #ab9ff2; --hema-soft: #29233f; --eosin: #f27ca8; --eosin-soft: #3b1f2e; color-scheme: dark; }}
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; background: var(--bg); color: var(--ink); font: 400 15px/1.55 var(--f-body); }}
.wrap {{ max-width: 860px; margin: 0 auto; padding-block: 36px 56px;
  padding-left: max(16px, env(safe-area-inset-left, 0px)); padding-right: max(16px, env(safe-area-inset-right, 0px));
  display: grid; grid-template-columns: minmax(0, 1fr); gap: 26px; }}
.eyebrow {{ margin: 0; font: 600 11px/1.2 var(--f-mono); letter-spacing: .12em; text-transform: uppercase; color: var(--eosin); }}
h1 {{ margin: 8px 0 10px; font: 700 clamp(26px, 5.4vw, 38px)/1.1 var(--f-display); text-wrap: balance; }}
.lead {{ margin: 0; max-width: 62ch; color: var(--muted); }}
.how {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 10px; margin-top: 18px; }}
.how div {{ padding: 12px 14px; border-radius: 10px; background: var(--hema-soft); font-size: 14px; }}
.how b {{ display: block; color: var(--hema); font-family: var(--f-mono); font-size: 12px; letter-spacing: .06em; text-transform: uppercase; margin-bottom: 2px; }}
.list {{ display: grid; gap: 14px; }}
.topic {{ border: 1px solid var(--line); border-radius: 14px; background: var(--surface); padding: 18px 20px; display: grid; gap: 6px; }}
.topic h2 {{ margin: 0; font: 600 19px/1.3 var(--f-display); }}
.topic h2 a {{ color: inherit; text-decoration: none; }}
.topic h2 a:hover {{ color: var(--hema); }}
.meta {{ margin: 0; color: var(--muted); font-variant-numeric: tabular-nums; }}
.code {{ margin: 0; font: 600 14px/1.4 var(--f-mono); color: var(--hema); overflow-wrap: anywhere; }}
.phrase {{ margin: 0; font-style: italic; color: var(--muted); }}
.links {{ display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; }}
.btn {{ display: inline-block; padding: 8px 14px; border-radius: 10px; border: 1.5px solid var(--line); color: var(--ink); text-decoration: none; font-weight: 500; }}
.btn:hover {{ border-color: var(--hema); }}
.btn.primary {{ background: var(--hema); border-color: var(--hema); color: var(--surface); }}
a:focus-visible {{ outline: 2px solid var(--eosin); outline-offset: 2px; }}
.foot {{ color: var(--muted); font-size: 13px; border-top: 1px solid var(--line); padding-top: 14px; }}
</style>
</head>
<body>
<div class="wrap">
  <header>
    <p class="eyebrow">Система запоминания · 2–3 группы</p>
    <h1>Деревья запоминания</h1>
    <p class="lead">Каждая тема разбита на 2–3 группы по простым признакам: буква, начало или конец слова, число букв, смысл. Каждое правило проверено на всех терминах, исключений нет. Конечные группы — по 3–5 терминов.</p>
    <div class="how">
      <div><b>Дерево</b>правило каждого узла, якорь и образ для группы</div>
      <div><b>Тренажёр</b>6 типов заданий, повторение по ошибкам</div>
      <div><b>PDF</b>шпаргалка A4 и карточки для печати с двух сторон</div>
    </div>
  </header>
  <main class="list">
    {"".join(items)}{empty}
  </main>
  <footer class="foot">Прогресс тренажёра хранится в браузере на этом устройстве.</footer>
</div>
</body>
</html>
'''


def main():
    if os.path.isdir(DOCS):
        shutil.rmtree(DOCS)
    os.makedirs(DOCS)
    open(os.path.join(DOCS, ".nojekyll"), "w").close()
    cards, used = [], set()
    for name, folder, tree in topics():
        data = M.load(tree)
        slug = data.get("slug") or translit_slug(name)
        while slug in used:
            slug += "-2"
        used.add(slug)
        nav = ('<nav class="site-nav" aria-label="Сайт"><a href="../">← Все темы</a><span class="sep"></span>'
               '<a href="shpargalka.pdf">Шпаргалка A4</a><a href="kartochki.pdf">Карточки для печати</a></nav>')
        html, data = render_page(tree, standalone=True, nav_html=nav)
        out = os.path.join(DOCS, slug)
        os.makedirs(out)
        with open(os.path.join(out, "index.html"), "w", encoding="utf-8") as f:
            f.write(html)
        cheat, cards_pdf = ensure_pdfs(folder, tree)
        shutil.copyfile(cheat, os.path.join(out, "shpargalka.pdf"))
        shutil.copyfile(cards_pdf, os.path.join(out, "kartochki.pdf"))
        form = "lat" if "lat" in data.get("trees", {}) else next(iter(data["trees"]))
        els = M.tree_elements(data, form)
        nodes = list(M.walk(data["trees"][form]["root"], els, form))
        leaves = [c for c, n, g in nodes if not n.get("children")]
        f = data["trees"][form].get("formula", {})
        cards.append({"slug": slug, "title": data.get("title", name), "n": len(data["elements"]),
                      "leaves": len(leaves), "depth": max((c.count(".") + 1 if c else 0) for c, _, _ in nodes),
                      "code": f.get("code", ""), "phrase": f.get("phrase", "")})
        print(f"тема «{name}» → docs/{slug}/")
    with open(os.path.join(DOCS, "index.html"), "w", encoding="utf-8") as f:
        f.write(index_html(cards))
    print(f"Готово: {DOCS}  (тем: {len(cards)})")


if __name__ == "__main__":
    main()
