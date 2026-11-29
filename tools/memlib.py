"""Общее ядро системы запоминания: признаки слов, проверяемые правила, обход дерева.

Правило (предикат) — JSON-объект. Несколько ключей в одном объекте = «И».
  {"has": "r"}              есть буква/сочетание (можно список — «любое из»)
  {"starts": "os"}          начинается на
  {"ends": "us"}            оканчивается на
  {"words": 2}              ровно столько слов (можно список)
  {"words_min": 2} / {"words_max": 1}
  {"len": 9} / {"len_min": 8} / {"len_max": 10}     число БУКВ (без пробелов и знаков)
  {"parity": "even"|"odd"}  чётное / нечётное число букв
  {"syll": 3} / {"syll_min": 3} / {"syll_max": 4}   число слогов (по гласным)
  {"double": true}          есть удвоенная буква подряд (сс, ll)
  {"vowel_start": true}     начинается с гласной
  {"first_in": "a-l"}       первая буква в диапазоне алфавита
  {"tag": "кровь"}          смысловой признак: тег у элемента (поле "tags")
  {"on": "def", ...}        проверять другое поле (lat / rus / def) вместо формы дерева
  {"not": {...}}, {"all": [...]}, {"any": [...]}
  {"else": true}            «все остальные» — только последний ребёнок узла
"""
import json
import math
import re

LAT_ALPHA = "abcdefghijklmnopqrstuvwxyz"
RUS_ALPHA = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"
VOWELS = set("aeiouy" + "аеёиоуыэюя")
LAT_DIPHTHONGS = ("ae", "oe", "au", "eu")
FORM_NAMES = {"lat": "латынь", "rus": "русский", "def": "определение"}
TREE_PREFIX = {"lat": "Л", "rus": "Р"}


# ---------- признаки строки ----------

def norm(s):
    return (s or "").lower().strip()


def letters(s):
    return [c for c in norm(s) if c.isalpha()]


def words(s):
    return [w for w in re.split(r"\s+", (s or "").strip()) if w]


def n_letters(s):
    return len(letters(s))


def n_syllables(s):
    t = "".join(c if c.isalpha() else " " for c in norm(s))
    count, i = 0, 0
    while i < len(t):
        c = t[i]
        if c in VOWELS:
            count += 1
            if c in LAT_ALPHA and t[i:i + 2] in LAT_DIPHTHONGS:
                i += 2
                continue
        i += 1
    return count


def has_double(s):
    for w in words(norm(s)):
        lw = [c for c in w if c.isalpha()]
        if any(a == b for a, b in zip(lw, lw[1:])):
            return True
    return False


def first_letter(s):
    ls = letters(s)
    return ls[0] if ls else ""


def alpha_range(spec):
    """«a-l» -> множество букв от a до l включительно (латиница или кириллица)."""
    a, b = [x.strip().lower() for x in spec.split("-", 1)]
    for alpha in (LAT_ALPHA, RUS_ALPHA):
        if a in alpha and b in alpha:
            i, j = alpha.index(a), alpha.index(b)
            return set(alpha[i:j + 1])
    raise ValueError(f"Непонятный диапазон алфавита: {spec}")


def aslist(v):
    return v if isinstance(v, list) else [v]


# ---------- правила ----------

KNOWN_KEYS = {"has", "starts", "ends", "words", "words_min", "words_max", "len", "len_min",
              "len_max", "parity", "syll", "syll_min", "syll_max", "double", "vowel_start",
              "first_in", "tag", "on", "not", "all", "any", "else"}


def ev(pred, el, form):
    """Проверка правила на элементе. form — поле по умолчанию (lat/rus)."""
    if pred.get("else"):
        raise ValueError("«else» нельзя проверять напрямую — он вычисляется на уровне узла")
    unknown = set(pred) - KNOWN_KEYS
    if unknown:
        raise ValueError(f"Неизвестные ключи правила: {sorted(unknown)}")
    field = pred.get("on", form)
    s = el.get(field, "") or ""
    t = norm(s)
    for k, v in pred.items():
        if k == "on":
            continue
        if k == "has":
            ok = any(norm(x) in t for x in aslist(v))
        elif k == "starts":
            ok = any(t.startswith(norm(x)) for x in aslist(v))
        elif k == "ends":
            ok = any(t.endswith(norm(x)) for x in aslist(v))
        elif k == "words":
            ok = len(words(s)) in aslist(v)
        elif k == "words_min":
            ok = len(words(s)) >= v
        elif k == "words_max":
            ok = len(words(s)) <= v
        elif k == "len":
            ok = n_letters(s) in aslist(v)
        elif k == "len_min":
            ok = n_letters(s) >= v
        elif k == "len_max":
            ok = n_letters(s) <= v
        elif k == "parity":
            ok = (n_letters(s) % 2 == 0) == (v == "even")
        elif k == "syll":
            ok = n_syllables(s) in aslist(v)
        elif k == "syll_min":
            ok = n_syllables(s) >= v
        elif k == "syll_max":
            ok = n_syllables(s) <= v
        elif k == "double":
            ok = has_double(s) == bool(v)
        elif k == "vowel_start":
            ok = (first_letter(s) in VOWELS) == bool(v)
        elif k == "first_in":
            ok = first_letter(s) in alpha_range(v)
        elif k == "tag":
            ok = any(x in (el.get("tags") or []) for x in aslist(v))
        elif k == "not":
            ok = not ev(v, el, form)
        elif k == "all":
            ok = all(ev(p, el, form) for p in v)
        elif k == "any":
            ok = any(ev(p, el, form) for p in v)
        else:  # pragma: no cover
            raise ValueError(k)
        if not ok:
            return False
    return True


def _q(x):
    # одиночную букву пишем заглавной: латинская r в строчном виде похожа на русскую г
    if len(x) == 1 and x.isalpha():
        x = x.upper()
    return "«" + x + "»"


def describe(pred):
    """Человекочитаемое описание правила по-русски."""
    if pred.get("else"):
        return "все остальные"
    parts = []
    on = pred.get("on")
    for k, v in pred.items():
        if k == "on":
            continue
        vs = aslist(v)
        if k == "has":
            parts.append("есть " + " или ".join(_q(x) for x in vs))
        elif k == "starts":
            parts.append("начинается на " + " или ".join(_q(x + "-") for x in vs))
        elif k == "ends":
            parts.append("оканчивается на " + " или ".join(_q("-" + x) for x in vs))
        elif k == "words":
            parts.append(" или ".join(str(x) for x in vs) + " " + plural(vs[-1], "слово", "слова", "слов"))
        elif k == "words_min":
            parts.append(f"{v}+ слов")
        elif k == "words_max":
            parts.append(f"не больше {v} " + plural(v, "слова", "слов", "слов"))
        elif k == "len":
            parts.append(" или ".join(str(x) for x in vs) + " букв")
        elif k == "len_min":
            parts.append(f"{v}+ букв")
        elif k == "len_max":
            parts.append(f"до {v} букв")
        elif k == "parity":
            parts.append("чётное число букв" if v == "even" else "нечётное число букв")
        elif k == "syll":
            parts.append(" или ".join(str(x) for x in vs) + " " + plural(vs[-1], "слог", "слога", "слогов"))
        elif k == "syll_min":
            parts.append(f"{v}+ слогов")
        elif k == "syll_max":
            parts.append(f"до {v} слогов")
        elif k == "double":
            parts.append("есть удвоенная буква" if v else "нет удвоенных букв")
        elif k == "vowel_start":
            parts.append("начинается с гласной" if v else "начинается с согласной")
        elif k == "first_in":
            a, b = v.split("-", 1)
            parts.append(f"первая буква {a.upper()}–{b.upper()}")
        elif k == "tag":
            parts.append(" или ".join(_q(x) for x in vs))
        elif k == "not":
            parts.append(negate(describe(v)))
        elif k == "all":
            parts.append(" и ".join(describe(p) for p in v))
        elif k == "any":
            parts.append(" или ".join(describe(p) for p in v))
    text = " и ".join(parts)
    if on:
        text = f"[{FORM_NAMES.get(on, on)}] " + text
    return text


def negate(text):
    for a, b in (("есть удвоенная", "нет удвоенной"), ("есть ", "нет "), ("начинается на ", "не начинается на "),
                 ("оканчивается на ", "не оканчивается на "), ("начинается с гласной", "начинается с согласной"),
                 ("чётное", "нечётное")):
        if text.startswith(a):
            return b + text[len(a):]
    return "не " + text


def plural(n, one, few, many):
    try:
        n = int(n)
    except (TypeError, ValueError):
        return many
    if n % 10 == 1 and n % 100 != 11:
        return one
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return few
    return many


# ---------- разбиение узла и обход дерева ----------

def partition(children, els, form):
    """Раскладывает элементы по детям узла.
    Возвращает (groups, problems): groups[i] — список элементов i-го ребёнка,
    problems — список строк (пересечения, непокрытые элементы, ошибки в «else»)."""
    problems = []
    groups = [[] for _ in children]
    else_idx = [i for i, ch in enumerate(children) if (ch.get("test") or {}).get("else")]
    if len(else_idx) > 1:
        problems.append("больше одного «else» в узле")
    if else_idx and else_idx[0] != len(children) - 1:
        problems.append("«else» должен быть последним ребёнком")
    for el in els:
        hits = [i for i, ch in enumerate(children)
                if not (ch.get("test") or {}).get("else") and ev(ch["test"], el, form)]
        if len(hits) > 1:
            names = ", ".join(_q(children[i].get("label", str(i + 1))) for i in hits)
            problems.append(f"{show(el, form)} подходит сразу под несколько групп: {names}")
            continue
        if not hits:
            if else_idx:
                groups[else_idx[0]].append(el)
            else:
                problems.append(f"{show(el, form)} не подходит ни под одну группу")
            continue
        groups[hits[0]].append(el)
    return groups, problems


def show(el, form):
    return f"#{el['id']} {_q(el.get(form) or '?')}"


def walk(node, els, form, code=""):
    """Обход дерева: yield (code, node, элементы_узла)."""
    yield code, node, els
    ch = node.get("children")
    if not ch:
        return
    groups, _ = partition(ch, els, form)
    for i, (child, g) in enumerate(zip(ch, groups), 1):
        yield from walk(child, g, form, f"{code}.{i}" if code else str(i))


def node_at(root, code):
    node = root
    if not code:
        return node
    for part in code.split("."):
        node = node["children"][int(part) - 1]
    return node


def tree_elements(data, form):
    return [e for e in data["elements"] if (e.get(form) or "").strip()]


def count_code(node, els, form):
    """Числовой код дерева: 15(10(5+5)+5)."""
    ch = node.get("children")
    if not ch:
        return str(len(els))
    groups, _ = partition(ch, els, form)
    return f"{len(els)}(" + "+".join(count_code(c, g, form) for c, g in zip(ch, groups)) + ")"


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def save(path, data):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)
        f.write("\n")


def entropy_bits(sizes):
    n = sum(sizes)
    return -sum(s / n * math.log2(s / n) for s in sizes if s)
