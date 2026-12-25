#!/usr/bin/env python3
"""PDF для печати: шпаргалка-дерево A4 и двусторонние карточки под принтер пользователя.

    python3 tools/make_pdf.py <тема>/дерево.json

Создаёт рядом с деревом:
  шпаргалка.pdf          — оба дерева с формулами (односторонняя печать, масштаб 100 %);
  карточки.pdf           — двусторонние карточки: нечётные страницы — лицевые, чётные — обороты,
                           обороты уже повёрнуты под принтер пользователя (навык printer);
  карточки_превью.png    — проверка глазами: слева лицевая сторона, справа оборот.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from html import escape
from importlib.util import find_spec
from math import ceil
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402
import verify as V  # noqa: E402
from build_page import flatten  # noqa: E402

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
MAKE_CARDS = os.path.expanduser("~/.claude/skills/printer/scripts/make_cards.py")
PFX = {"lat": "Л", "rus": "Р"}
NAME = {"lat": "Латынь", "rus": "Русский"}
OTHER = {"lat": "rus", "rus": "lat"}
EOSIN, HEMA = "#b0306a", "#3f3180"
POINTS = ("Название", "Назначение", "Состав", "Способ получения", "Практическое применение")
CARD_WIDTH, CARD_HEIGHT = 100, 37
NORMAL_ANSWER_PT, COMPACT_ANSWER_PT = 9.5, 8.5


def tag(form, code):
    return PFX[form] + (code or "")


def path_text(flat, code):
    by = {n["code"]: n for n in flat["nodes"]}
    out, c = [], code
    while c:
        out.insert(0, by[c]["label"])
        c = by[c]["parent"]
    return " → ".join(out) or "все термины"


def same_structure(flats):
    """True, если латинское и русское деревья делят термины одинаково (те же узлы и составы)."""
    if set(flats) != {"lat", "rus"}:
        return False
    a = {n["code"]: sorted(n["items"]) for n in flats["lat"]["nodes"]}
    b = {n["code"]: sorted(n["items"]) for n in flats["rus"]["nodes"]}
    return a == b


def both(text_lat, text_rus):
    return text_lat if not text_rus or text_lat == text_rus else f"{text_lat} ({text_rus})"


def term_name(element, form):
    return (element.get("short") if form == "rus" else None) or element[form]


# ---------- шпаргалка ----------

def steps_line(element):
    """Методика термина (поле steps) одной строкой: 1) … 2) …"""
    steps = element.get("steps") or []
    if not steps:
        return ""
    text = " ".join(f"<b>{i})</b>&nbsp;{escape(s)}." for i, s in enumerate(steps, 1))
    why = f'<br><i>Почему так: {escape(element["why"])}</i>' if element.get("why") else ""
    return f'<div class="steps">{escape(element.get("def", ""))}<br>{text}{why}</div>'


def cheat_html(data, flats):
    els = {e["id"]: e for e in data["elements"]}
    parts = []
    merged = same_structure(flats)
    rus_by = {n["code"]: n for n in flats["rus"]["nodes"]} if merged else {}
    for form, flat in flats.items():
        if merged and form == "rus":
            continue
        f = flat["formula"]
        rows = "".join(f'<tr><th>{k}</th><td class="{c}">{escape(v)}</td></tr>'
                       for k, v, c in (("Код", f.get("code", ""), "code"), ("Аббревиатура", f.get("abbr", ""), ""),
                                       ("Фраза", f.get("phrase", ""), "")) if v)
        nodes = []
        for n in flat["nodes"]:
            pad = n["depth"] * 4.5
            r = rus_by.get(n["code"])
            label = n["label"] if n["code"] else "все термины"
            if r and n["code"]:
                label = both(label, r["label"])
            code_tag = tag(form, n["code"]) + (f'/{tag("rus", n["code"])}' if r else "")
            head = (f'<span class="tag">{code_tag}</span> <b>{escape(label)}</b>'
                    f' <span class="cnt">{n["count"]}</span>')
            if n["anchor"]:
                head += f' <span class="anc">· {escape(n["anchor"])}</span>'
            body = ""
            if not n["leaf"]:
                body = f'<div class="rule">делим: {escape(both(n["rule"], r["rule"]) if r else n["rule"])}</div>'
            else:
                items = "".join(f'<li><b>{escape(term_name(els[i], form))}</b>'
                                f'{" — " + escape(els[i][OTHER[form]]) if els[i].get(OTHER[form]) else ""}{steps_line(els[i])}</li>'
                                for i in n["items"])
                img = f'<div class="img">{escape(n["image"])}</div>' if n["image"] else ""
                body = f'{img}<ul>{items}</ul>'
            nodes.append(f'<div class="node{" leaf" if n["leaf"] else ""}" style="margin-left:{pad}mm">{head}{body}</div>')
        title = "Латынь и русский — одно дерево" if merged else NAME[form]
        if merged:
            note = flat["nodes"][0].get("note") or "Оба языка делятся одинаково."
            rows += f'<tr><th>Заметка</th><td>{escape(note)}</td></tr>'
        parts.append(f'<section><h2>{title}</h2><table class="f">{rows}</table>'
                     f'<div class="tree">{"".join(nodes)}</div></section>')
    css = f"""
@page {{ size: A4; margin: 12mm 12mm 12mm 12mm; }}
* {{ box-sizing: border-box; }}
body {{ font: 9pt/1.3 Arial, sans-serif; color: #1b1726; margin: 0; }}
h1 {{ font-size: 15pt; margin: 0 0 1mm; }}
.sub {{ color: #666; margin: 0 0 4mm; }}
h2 {{ font-size: 11pt; margin: 4mm 0 2mm; color: {HEMA}; border-bottom: 0.3mm solid #ddd; padding-bottom: 1mm; }}
section {{ break-inside: auto; }}
table.f {{ border-collapse: collapse; margin-bottom: 2.5mm; width: 100%; table-layout: fixed; }}
table.f th {{ text-align: left; width: 26mm; font-weight: 400; color: #777; vertical-align: top; padding: 0.6mm 2mm 0.6mm 0; }}
table.f td {{ padding: 0.6mm 0; overflow-wrap: anywhere; }}
td.code {{ font: 700 10pt "Courier New", monospace; color: {HEMA}; }}
.tree {{ column-count: 2; column-gap: 7mm; }}
.node {{ break-inside: avoid; margin-bottom: 1.6mm; }}
.node.leaf {{ border-left: 0.6mm solid {EOSIN}; padding-left: 2mm; }}
.tag {{ font: 700 8pt "Courier New", monospace; color: {HEMA}; }}
.cnt {{ color: #888; }}
.anc {{ color: {EOSIN}; font-weight: 700; }}
.steps {{ margin: 0.3mm 0 1mm; color: #333; font-size: 8pt; line-height: 1.25; }}
.rule, .img {{ color: #555; font-style: italic; }}
ul {{ margin: 0.5mm 0 0; padding-left: 4mm; }}
.algorithm {{ break-inside: avoid; border: 0.3mm solid #ddd; padding: 2mm 3mm; }}
.algorithm ol {{ display: flex; flex-wrap: wrap; column-gap: 6mm; margin: 1mm 0 0; padding-left: 4mm; }}
.algorithm li {{ margin-right: 2mm; }}
.algorithm + .sub {{ margin-top: 1mm; }}
.dense {{ font-size: 8pt; line-height: 1.22; }}
.dense .steps {{ font-size: 7.4pt; line-height: 1.2; margin-bottom: 0.6mm; }}
.dense .node {{ margin-bottom: 1.1mm; }}
.dense .node.leaf {{ break-inside: auto; }} .dense li {{ break-inside: avoid; }}
.dense h2 {{ margin: 2mm 0 1mm; }} .dense .sub {{ margin-bottom: 2mm; }}
.with-characteristics .tree {{ line-height: 1.23; }}
.with-characteristics .node {{ margin-bottom: 1.3mm; }}
"""
    n = len(data["elements"])
    source = f'<p class="sub">{escape(data["source"])}</p>' if data.get("classes") and data.get("source") else ""
    algorithm = ""
    if data.get("classes"):
        points = "".join(f"<li>{point}</li>" for point in POINTS)
        algorithm = (f'<div class="algorithm"><b>Порядок ответа о препарате</b>'
                     f'<ol>{points}</ol></div>')
    # механизмы («Почему так») удлиняют шпаргалку: чуть мельче, чтобы осталась на одном листе
    dense = any(e.get("why") for e in data["elements"])
    body_class = ' class="with-characteristics"' if algorithm else ' class="dense"' if dense else ""
    return (f'<!doctype html><html lang="ru"><head><meta charset="utf-8"><title>{escape(data.get("title", ""))}</title>'
            f'<style>{css}</style></head><body{body_class}><h1>{escape(data.get("title", ""))}</h1>'
            f'<p class="sub">{n} {M.plural(n, "термин", "термина", "терминов")} · каждый термин ровно в одной группе, '
            f'исключений нет</p>{algorithm}{source}{"".join(parts)}</body></html>')


# ---------- карточки ----------

def fit(html_text, n_chars, base_pt, capacity):
    """Уменьшает шрифт длинного текста, чтобы он поместился на карточке 100 × 37 мм.
    capacity — сколько знаков помещается при base_pt; площадь текста растёт как квадрат кегля."""
    if n_chars <= capacity:
        return html_text
    pt = max(base_pt * 0.45, base_pt * (capacity / n_chars) ** 0.5)
    return f'<span style="font-size:{pt:.1f}pt;line-height:1.12">{html_text}</span>'


def characteristic(element, classes):
    """Пять пунктов. Уточнение препарата заменяет общий ответ для класса."""
    cls = classes.get(element.get("cls"))
    if cls is None:
        return []
    specific = element.get("ch") or {}
    values = [term_name(element, "rus")]
    for key in ("purpose", "composition", "production", "application"):
        value = (specific.get(key) or "").strip()
        if not value or value.lower().startswith(("как у класса", "как у группы", "как в группе")):
            value = cls.get(key) or ""
        if isinstance(value, list):
            value = " ".join(sentence.rstrip(". ") + "." for sentence in value if sentence.strip())
        values.append(value or "Не указано.")
    return values


def characteristic_back(values, size):
    rows = []
    for i, (label, value) in enumerate(zip(POINTS, values), 1):
        rows.append(f'<div style="margin-bottom:0.45mm">'
                    f'<b style="color:{HEMA}">{i}. {label}</b>&ensp;{escape(value)}</div>')
    return (f'<div class="answer" style="display:flow-root;text-align:left;'
            f'font:400 {size}pt/1.13 Arial,sans-serif;overflow-wrap:anywhere">{"".join(rows)}</div>')


def characteristic_layout(data, tmp):
    """Замеряем каждый ответ в Chrome, чтобы таблица не растягивала строки оборота."""
    classes = data.get("classes") or {}
    points = {}
    for element in data["elements"]:
        answer = characteristic(element, classes)
        if answer:
            points[element["id"]] = answer
    if not points:
        return {}, CARD_HEIGHT
    answers = "".join(characteristic_back(answer, NORMAL_ANSWER_PT) for answer in points.values())
    # 100 мм за вычетом полей по 3 мм, рамки и запаса на округление при печати.
    script = f"""
<script>
const heights = [...document.querySelectorAll('.answer')].map(answer => {{
    const normal = answer.getBoundingClientRect().height;
    answer.style.fontSize = '{COMPACT_ANSWER_PT}pt';
    return [normal, answer.getBoundingClientRect().height];
}});
document.getElementById('heights').textContent = JSON.stringify(heights);
</script>
"""
    src = Path(tmp) / "measure.html"
    src.write_text('<!doctype html><meta charset="utf-8"><style>.answer{width:93.5mm}</style>'
                   f'{answers}<pre id="heights"></pre>{script}', encoding="utf-8")
    dom = subprocess.run([CHROME, "--headless=new", "--disable-gpu",
                          f"--user-data-dir={Path(tmp) / 'measure-profile'}", "--dump-dom", src.as_uri()],
                         check=True, capture_output=True, text=True).stdout
    match = re.search(r'<pre id="heights">(.*?)</pre>', dom)
    if not match:
        raise ValueError("Chrome не вернул высоту ответов.")
    heights = json.loads(match[1])
    # CSS-пиксели переводим в мм и учитываем поля сверху и снизу плюс рамку.
    height = max(CARD_HEIGHT, ceil(max(compact for _, compact in heights) * 25.4 / 96 + 3))
    available = (height - 3) * 96 / 25.4
    cards_by_id = {i: characteristic_back(answer, NORMAL_ANSWER_PT if normal <= available else COMPACT_ANSWER_PT)
                   for (i, answer), (normal, _) in zip(points.items(), heights, strict=True)}
    return cards_by_id, height


def cards(data, flats, characteristics):
    els = {e["id"]: e for e in data["elements"]}
    forms = list(flats)
    merged = same_structure(flats)
    out = []
    small = 'style="font-size:10.5pt;font-weight:400;color:#555;display:block;margin-top:1mm"'
    for e in data["elements"]:
        front_form = "lat" if e.get("lat") else "rus"
        back_form = OTHER[front_form]
        front_text = term_name(e, front_form)
        answer = characteristics.get(e["id"])
        if answer:
            front = fit(escape(front_text), len(front_text), 19, 60)
            prompt = '<span ' + small + '>Расскажите о препарате по пяти пунктам</span>'
            out.append({"front": front + prompt, "color": EOSIN, "back": answer})
            continue
        codes, anchor = [], ""
        for form in forms:
            code = flats[form]["leafOf"].get(e["id"])
            if code is not None:
                codes.append(tag(form, code))
                leaf = next(n for n in flats[form]["nodes"] if n["code"] == code)
                anchor = anchor or leaf["anchor"]
        back = fit(escape(e.get("def", "")), len(e.get("def", "")), 11, 150)
        if codes:
            line = " · ".join(codes) + (f" — {anchor}" if anchor else "")
            back += f'<div style="font-size:9pt;color:#555;margin-top:1mm">{escape(line)}</div>'
        # без второго языка оборот не повторяет лицевую сторону: там только определение
        out.append({"front": fit(escape(front_text), len(front_text), 19, 60), "back_title": e.get(back_form) or None,
                    "color": EOSIN, "back": back})
        if len(e.get("steps") or []) >= 3:  # в двух шагах порядок очевиден
            text = "".join(f"<div><b>{i}.</b> {escape(s)}</div>" for i, s in enumerate(e["steps"], 1))
            prompt = f"<span {small}>Реактивы по порядку?</span>"
            out.append({"front": fit(escape(front_text), len(front_text), 19, 60) + prompt, "color": EOSIN,
                        "back": fit(f'<div style="text-align:left">{text}</div>', sum(map(len, e["steps"])) + 20 * len(e["steps"]), 11, 170)})
    for form in forms:
        if merged and form == "rus":
            continue
        flat = flats[form]
        by = {n["code"]: n for n in flat["nodes"]}
        rus = {n["code"]: n for n in flats["rus"]["nodes"]} if merged else {}
        for n in flat["nodes"]:
            t = tag(form, n["code"]) + (f' / {tag("rus", n["code"])}' if merged else "")
            if n["leaf"]:
                names = "; ".join(term_name(els[i], form) for i in n["items"])
                if merged:
                    names += " / " + "; ".join(term_name(els[i], "rus") for i in n["items"])
                back = fit(escape(names), len(names), 11, 170)
                front = (f'{t}<span {small}>{escape(path_text(flat, n["code"]))}'
                         f'<br>{n["count"]} {M.plural(n["count"], "термин", "термина", "терминов")} — какие?</span>')
                out.append({"front": front, "back_title": n["anchor"] or n["label"], "color": HEMA, "back": back})
            else:
                where = path_text(flat, n["code"]) if n["code"] else "всё дерево"
                front = (f'{t}<span {small}>{escape(where)} ({n["count"]})'
                         f'<br>по какому правилу делится?</span>')
                kids = " / ".join(f'{by[c]["label"]} ({by[c]["count"]})' for c in n["children"])
                rule = both(n["rule"], rus[n["code"]]["rule"]) if merged else n["rule"]
                out.append({"front": front, "back_title": rule, "color": HEMA, "back": escape(kids)})
    return out


def pdf_preview(renderer, pdf, output, tmp):
    from PIL import Image

    stem = Path(tmp) / "preview"
    subprocess.run([renderer, "-r", "96", "-png", pdf, str(stem)], check=True)
    pages = sorted(stem.parent.glob("preview-*.png"), key=lambda p: int(p.stem.split("-")[-1]))
    with Image.open(pages[0]) as first:
        width, height = first.size
    sheets = len(pages) // 2
    preview = Image.new("RGB", (2 * width + 30, (height + 20) * sheets - 20), "white")
    for i, page in enumerate(pages):
        x = width + 30 if i % 2 else 0
        y = (height + 20) * (i // 2)
        with Image.open(page) as img:
            preview.paste(img, (x, y))
    preview.save(output)
    print(f"Превью: {output} (слева лицевая, справа оборот, как он лежит в файле)")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    path = sys.argv[1]
    data = M.load(path)
    for e in data["elements"]:
        e["id"] = str(e["id"])
    for form in data.get("trees", {}):
        errors, *_ = V.check_tree(data, form, write=False)
        if errors:
            sys.exit("PDF не собран: сначала исправьте ошибки (tools/verify.py).")
    flats = {f: flatten(data, f) for f in ("lat", "rus") if f in data.get("trees", {})}
    folder = os.path.dirname(os.path.abspath(path))
    with tempfile.TemporaryDirectory(prefix="memtree-") as tmp:
        src = Path(tmp) / "cheat.html"
        src.write_text(cheat_html(data, flats), encoding="utf-8")
        out = os.path.join(folder, "шпаргалка.pdf")
        subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-pdf-header-footer",
                        f"--user-data-dir={os.path.join(tmp, 'chrome')}", f"--print-to-pdf={out}", src.as_uri()],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print("Готово:", out, flush=True)

        characteristics, height = characteristic_layout(data, tmp)
        cj = os.path.join(tmp, "cards.json")
        with open(cj, "w", encoding="utf-8") as f:
            json.dump(cards(data, flats, characteristics), f, ensure_ascii=False)
        pdf = os.path.join(folder, "карточки.pdf")
        preview = os.path.join(folder, "карточки_превью.png")
        renderer = shutil.which("pdftoppm") if find_spec("PIL") else None
        command = [sys.executable, MAKE_CARDS, cj, pdf,
                   "--w", str(CARD_WIDTH), "--h", str(height), "--front-pt", "19", "--back-pt", "11",
                   "--title", data.get("title", "Карточки")]
        if renderer is None:
            command.extend(["--preview", preview])
        subprocess.run(command, check=True)
        if renderer is not None:
            pdf_preview(renderer, pdf, preview, tmp)


if __name__ == "__main__":
    main()
