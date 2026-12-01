#!/usr/bin/env python3
"""Собирает интерактивную страницу (дерево + тренажёр) из проверенного дерево.json.

    python3 tools/build_page.py <тема>/дерево.json        -> <тема>/страница.html (для Artifact)

Сначала запускает ту же проверку, что verify.py: с ошибками страница не собирается.
Принадлежность элементов к группам вычисляется здесь, по правилам, — страница
получает уже готовые составы групп и подсказки для упражнения «признак → термин».
Для сайта на GitHub Pages ту же страницу собирает tools/build_site.py (render_page(..., standalone=True)).
"""
import hashlib
import json
import os
import sys
from html import escape
from itertools import combinations

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402
import verify as V  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def clue_features(el, form):
    s = (el.get("short") or el[form]) if form == "rus" else el[form]
    w = len(M.words(s))
    return [
        ("first", f"первая буква «{M.first_letter(s)}»"),
        ("len", f"{M.n_letters(s)} {M.plural(M.n_letters(s), 'буква', 'буквы', 'букв')}"),
        ("last", f"последняя буква «{M.letters(s)[-1] if M.letters(s) else ''}»"),
        ("syll", f"{M.n_syllables(s)} {M.plural(M.n_syllables(s), 'слог', 'слога', 'слогов')}"),
        ("words", f"{w} {M.plural(w, 'слово', 'слова', 'слов')}"),
    ]


def clues_for_leaf(group, form):
    """Минимальный набор признаков (1–3), который отличает каждый элемент внутри листа."""
    out = {}
    feats = {e["id"]: clue_features(e, form) for e in group}
    for e in group:
        mine = feats[e["id"]]
        others = [feats[o["id"]] for o in group if o["id"] != e["id"]]
        found = None
        for k in (1, 2, 3):
            for combo in combinations(range(len(mine)), k):
                if all(any(mine[i][1] != o[i][1] for i in combo) for o in others):
                    found = [mine[i][1] for i in combo]
                    break
            if found:
                break
        if not found:
            other = "rus" if form == "lat" else "lat"
            found = [f"перевод: «{e.get(other, '?')}»"] if e.get(other) else [mine[0][1]]
        out[e["id"]] = found
    return out


def flatten(data, form):
    tree = data["trees"][form]
    els = M.tree_elements(data, form)
    nodes, leaf_of, clues = [], {}, {}
    for code, node, group in M.walk(tree["root"], els, form):
        ch = node.get("children") or []
        parent = None if not code else (code.rsplit(".", 1)[0] if "." in code else "")
        nodes.append({
            "code": code, "parent": parent, "depth": 0 if not code else code.count(".") + 1,
            "label": node.get("label", "все элементы"), "rule": node.get("rule", ""),
            "test": M.describe(node["test"]) if node.get("test") else "",
            "anchor": node.get("anchor", ""), "image": node.get("image", ""), "note": node.get("note", ""),
            "count": len(group), "items": [e["id"] for e in group],
            "children": [f"{code}.{i}" if code else str(i) for i in range(1, len(ch) + 1)],
            "leaf": not ch, "no_rule": bool(node.get("no_rule")),
        })
        if not ch:
            for e in group:
                leaf_of[e["id"]] = code
            clues.update(clues_for_leaf(group, form))
    return {"formula": tree.get("formula", {}), "nodes": nodes, "leafOf": leaf_of, "clues": clues}


def load_checked(path):
    """Загружает дерево и останавливается, если проверка находит ошибки."""
    data = M.load(path)
    for e in data["elements"]:
        e["id"] = str(e["id"])
    bad = 0
    for form in data.get("trees", {}):
        errors, *_ = V.check_tree(data, form, write=False)
        for x in errors:
            print("ОШИБКА:", x)
        bad += len(errors)
    if bad:
        sys.exit(f"{path}: страница не собрана — сначала исправьте ошибки (tools/verify.py).")
    return data


def slug_of(data, path):
    return data.get("slug") or "t" + hashlib.sha1(data.get("title", path).encode("utf-8")).hexdigest()[:10]


def render_page(path, standalone=False, nav_html=""):
    """HTML страницы. standalone=True — полный документ для сайта (doctype, head)."""
    data = load_checked(path)
    page = {
        "title": data.get("title", "Тема"), "slug": slug_of(data, path), "source": data.get("source", ""),
        "elements": {
            e["id"]: {"lat": e.get("lat", ""), "rus": e.get("short") or e.get("rus", ""), "def": e.get("def", "")}
            for e in data["elements"]
        },
        "forms": {f: flatten(data, f) for f in ("lat", "rus") if f in data.get("trees", {})},
    }
    blob = json.dumps(page, ensure_ascii=False).replace("<", "\\u003c")
    with open(os.path.join(HERE, "page_template.html"), encoding="utf-8") as f:
        html = f.read()
    html = html.replace("__PAGE_TITLE__", escape(page["title"]))
    html = html.replace("<!--__NAV__-->", nav_html)
    html = html.replace("/*__DATA__*/", blob)
    if standalone:
        html = ('<!doctype html>\n<html lang="ru">\n<head>\n<meta charset="utf-8">\n'
                '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
                '<style>:root{padding-top:env(safe-area-inset-top,0px);padding-bottom:env(safe-area-inset-bottom,0px)}'
                'body{margin:0}img{max-width:100%}[hidden]{display:none!important}</style>\n'
                '</head>\n<body>\n' + html + '\n</body>\n</html>\n')
    return html, data


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    path = sys.argv[1]
    html, _ = render_page(path)
    out = os.path.join(os.path.dirname(os.path.abspath(path)), "страница.html")
    with open(out, "w", encoding="utf-8") as f:
        f.write(html)
    print(f"Записано: {out}  ({len(html) // 1024} КБ)")


if __name__ == "__main__":
    main()
