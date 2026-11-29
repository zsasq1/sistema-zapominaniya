#!/usr/bin/env python3
"""Поиск закономерностей: перебирает разбиения на 2–3 группы БЕЗ исключений и ранжирует их.

    # топ кандидатов для всей порции (форма lat или rus)
    python3 tools/analyze.py <тема>/элементы.json --form lat --top 15

    # кандидаты для подгруппы уже построенного дерева (узел Л1.2)
    python3 tools/analyze.py <тема>/дерево.json --form lat --path 1.2

    # черновик обоих деревьев -> дерево.json (потом руками: якоря, образы, формула)
    python3 tools/analyze.py <тема>/элементы.json --draft <тема>/дерево.json

Каждое разбиение без исключений по построению: группа = «подходит под правило»,
остальные идут в «не подходит» / «все остальные».
Оценка = информативность (энтропия размеров групп, бит) / сложность правила.
"""
import argparse
import math
import os
import sys
from itertools import combinations

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402

LEAF_MAX = 5

MORPHEMES = set("""
cyt blast clast oste chondr fibr lymph erythr leuc leuk thromb mono hepat nephr card gastr enter
neur derm angi vas haem hem aden arthr cephal cran cost pulmon pneum bronch trache laryng pharyng
rhin ophthalm ocul stomat gloss dent odont chol cyst hyster metr oophor orchi prostat ren splen
thyr thym pancreat rect proct sarc carcin onc path log scop tom ectom stom plast plas troph phag
phil phob megal macr micr poly olig hyper hypo endo ecto epi peri para sub supra infra inter intra
trans retro ante post pre pro anti contra itis oma osis algia emia aemia uria penia genesis lysis
rrhagia rrhoea ectasia scleros stenos plasia oide alis aris inus osus granul karyo nucle mast
plasm adip lip melan muc ser epitheli endotheli mesotheli
цит бласт класт остео хондр фибр лимф эритр лейк тромб моно гепат нефр кард гастр энтер мио нейр
невр дерм ангио гем аден артр пат лог скоп том эктом стом пласт троф фаг фил мега макро микро поли
олиго гипер гипо эндо экто эпи пери пара суб интер интра транс анти ома алгия емия урия пения
цитоз генез лиз склероз стеноз плазия гранул карио нукле плазм адип лип мелан эпители эндотели
""".split())
SUFFIXES = {"itis", "oma", "osis", "us", "um", "a", "ae", "is", "es", "ит", "ома", "оз", "ия", "ый", "ая", "ое"}


# ---------- кандидаты ----------

class Cand:
    __slots__ = ("tests", "groups", "cost", "kind", "score", "sig")

    def __init__(self, tests, groups, cost, kind):
        self.tests, self.groups, self.cost, self.kind = tests, groups, cost, kind
        self.score = M.entropy_bits([len(g) for g in groups]) / cost
        self.sig = frozenset(frozenset(e["id"] for e in g) for g in groups)


def morpheme_extra(sub, is_end=False):
    """Сколько «лишних» букв вокруг самой длинной морфемы внутри sub (99 — морфемы нет)."""
    if is_end and sub in SUFFIXES and len(sub) >= 2:
        return 0
    extras = [len(sub) - len(m) for m in MORPHEMES if len(m) >= 3 and m in sub]
    return min(extras) if extras else 99


def morpheme_bonus(sub, is_end=False):
    return morpheme_extra(sub, is_end) <= 2


def substring_tests(els, form):
    """{(kind, sub): set(ids)} для has / starts / ends."""
    out = {}
    for e in els:
        t = M.norm(e[form])
        alpha_only = "".join(c for c in t if c.isalpha() or c == " ")
        seen = set()
        for w_i, w in enumerate(alpha_only.split()):
            for L in range(1, 7):
                for i in range(0, len(w) - L + 1):
                    seen.add(("has", w[i:i + L]))
        letters_str = alpha_only.strip()
        for L in range(1, 9):
            if len(letters_str) >= L:
                p, s = letters_str[:L], letters_str[-L:]
                if " " not in p:
                    seen.add(("starts", p))
                if " " not in s:
                    seen.add(("ends", s))
        for key in seen:
            out.setdefault(key, set()).add(e["id"])
    return out


def sub_cost(kind, sub):
    L = len(sub)
    if kind in ("starts", "ends"):
        base = 1.0 if L == 1 else 0.9
        if morpheme_bonus(sub, kind == "ends"):
            base = 0.75
    else:
        base = 1.0 if L == 1 else (1.4 if L == 2 else 1.2 - 0.02 * (L - 3))
        if L >= 2 and morpheme_bonus(sub):
            base = 0.85 if L >= 3 else 0.9
    return base


def binary(test, members, els, cost, kind, min_size):
    a = [e for e in els if e["id"] in members]
    b = [e for e in els if e["id"] not in members]
    if len(a) < min_size or len(b) < min_size:
        return None
    return Cand([test, {"not": test}], [a, b], cost, kind)


def candidates(els, form, min_size):
    n = len(els)
    out = []
    singles = []  # (test, members, cost, kind) — для троек

    def keep(c):
        if c:
            out.append(c)

    # 1. буквы, сочетания, начала и концы (морфемы)
    for (kind, sub), ids in substring_tests(els, form).items():
        if len(ids) == n:
            continue
        cost = sub_cost(kind, sub)
        test = {kind: sub}
        singles.append((test, ids, cost, kind))
        keep(binary(test, ids, els, cost, kind, min_size))

    def ids_where(pred):
        return {e["id"] for e in els if M.ev(pred, e, form)}

    # 2. простые бинарные признаки
    simple = [({"vowel_start": True}, 1.0, "звук"), ({"double": True}, 1.2, "удвоение"),
              ({"parity": "even"}, 1.5, "чётность")]
    wc = sorted({len(M.words(e[form])) for e in els})
    for k in wc[:-1]:
        simple.append(({"words_max": k}, 1.0, "слова"))
    lens = sorted({M.n_letters(e[form]) for e in els})
    for k in lens[:-1]:
        simple.append(({"len_max": k}, 1.8, "длина"))
    syl = sorted({M.n_syllables(e[form]) for e in els})
    for k in syl[:-1]:
        simple.append(({"syll_max": k}, 1.7, "слоги"))
    for k in syl:
        simple.append(({"syll": k}, 1.8, "слоги"))
    firsts = sorted({M.first_letter(e[form]) for e in els})
    alpha = M.RUS_ALPHA if any(c in M.RUS_ALPHA for c in firsts) else M.LAT_ALPHA
    order = [c for c in alpha if c in firsts]
    for c in order[:-1]:
        simple.append(({"first_in": f"{alpha[0]}-{c}"}, 1.6, "алфавит"))
    tags = sorted({t for e in els for t in (e.get("tags") or [])})
    for t in tags:
        simple.append(({"tag": t}, 0.9, "смысл"))
    for test, cost, kind in simple:
        ids = ids_where(test)
        if 0 < len(ids) < n:
            singles.append((test, ids, cost, kind))
            keep(binary(test, ids, els, cost, kind, min_size))

    # 3. тройки по числовым признакам: ≤a / a<..≤b / >b
    def ternary_thresholds(getter, keymin, keymax, cost, kind, values):
        for a, b in combinations(values[:-1], 2):
            g1 = [e for e in els if getter(e) <= a]
            g2 = [e for e in els if a < getter(e) <= b]
            g3 = [e for e in els if getter(e) > b]
            if min(len(g1), len(g2), len(g3)) >= min_size:
                t1 = {keymax: a}
                t2 = {keymin: a + 1, keymax: b}
                t3 = {keymin: b + 1}
                out.append(Cand([t1, t2, t3], [g1, g2, g3], cost, kind))

    ternary_thresholds(lambda e: len(M.words(e[form])), "words_min", "words_max", 1.3, "слова", wc)
    ternary_thresholds(lambda e: M.n_letters(e[form]), "len_min", "len_max", 2.4, "длина", lens)
    ternary_thresholds(lambda e: M.n_syllables(e[form]), "syll_min", "syll_max", 2.3, "слоги", syl)
    for a, b in combinations(order[:-1], 2):
        ia, ib = order.index(a), order.index(b)
        ranges = [f"{alpha[0]}-{a}", f"{order[ia + 1]}-{b}", f"{order[ib + 1]}-{alpha[-1]}"]
        gs = [[e for e in els if M.ev({"first_in": r}, e, form)] for r in ranges]
        if min(map(len, gs)) >= min_size:
            out.append(Cand([{"first_in": r} for r in ranges], gs, 2.1, "алфавит"))

    # 4. тройки «A / B / остальные», где A и B не пересекаются
    pool = [s for s in singles if s[3] in ("ends", "starts", "has", "смысл") and len(s[1]) >= min_size]
    pool.sort(key=lambda s: -M.entropy_bits([len(s[1]), n - len(s[1])]) / s[2])
    pool = pool[:80]
    for (ta, ia, ca, ka), (tb, ib, cb, kb) in combinations(pool, 2):
        if ia & ib:
            continue
        rest = [e for e in els if e["id"] not in ia and e["id"] not in ib]
        if len(rest) < min_size:
            continue
        extra = 0.4 if ka == kb == "смысл" else (0.6 if ka == kb else 0.8)
        ga = [e for e in els if e["id"] in ia]
        gb = [e for e in els if e["id"] in ib]
        tests = [ta, tb, {"else": True}]
        if not rest:
            continue
        out.append(Cand(tests, [ga, gb, rest], max(ca, cb) + extra, ka + "+" + kb))

    # без дублей: одинаковое разбиение — оставляем самое дешёвое правило,
    # при равенстве — где морфема «чище», потом более короткое
    def tiebreak(c):
        t = c.tests[0]
        key = next((k for k in ("ends", "starts", "has") if k in t), None)
        extra = morpheme_extra(t[key], key == "ends") if key else 50
        length = sum(len(str(x)) for x in c.tests)
        # с морфемой — длиннее значит осмысленнее (-цит лучше -ит); без морфемы — короче проще
        return (round(c.cost, 3), extra, -length if extra < 99 else length)

    best = {}
    for c in out:
        prev = best.get(c.sig)
        if prev is None or tiebreak(c) < tiebreak(prev):
            best[c.sig] = c
    return sorted(best.values(), key=lambda c: -c.score)


def min_size_for(n, min_frac):
    return max(3, math.ceil(min_frac * n)) if n >= 6 else 2


def ranked(els, form, min_frac):
    n = len(els)
    c = candidates(els, form, min_size_for(n, min_frac))
    if not c and n >= 4:
        c = candidates(els, form, 2)
    return c


# ---------- черновик дерева ----------

def tree_cost(node):
    ch = node.get("children")
    if not ch:
        size = node["_n"]
        if node.get("no_rule"):
            return 2 + 0.3 * size
        return 0.7 if size < 3 else 0
    return node["_cost"] + sum(tree_cost(c) for c in ch)


def build(els, form, min_frac, lookahead):
    n = len(els)
    if n <= LEAF_MAX:
        return {"_n": n, "anchor": "", "image": ""}
    cands = ranked(els, form, min_frac)
    if not cands:
        return {"_n": n, "no_rule": True, "anchor": "", "image": ""}
    options = cands[:lookahead] if (lookahead and n >= 12) else cands[:1]

    def make(cand, la):
        node = {"_n": n, "_cost": cand.cost, "rule": rule_text(cand), "anchor": "", "image": "", "children": []}
        for test, g in zip(cand.tests, cand.groups):
            node["children"].append({"label": M.describe(test), "test": test, **build(g, form, min_frac, la)})
        return node

    if len(options) == 1:
        return make(options[0], lookahead)
    # сравнить несколько лучших вариантов по стоимости всего поддерева (жадно ниже),
    # затем перестроить победителя с просмотром вперёд и в глубине
    costs = [tree_cost(make(c, 0)) for c in options]
    return make(options[costs.index(min(costs))], lookahead)


def rule_text(c):
    if len(c.tests) == 2 and c.tests[1] == {"not": c.tests[0]}:
        return M.describe(c.tests[0]) + "?"
    return " / ".join(M.describe(t) for t in c.tests)


def strip_private(node):
    node.pop("_n", None)
    node.pop("_cost", None)
    for c in node.get("children", []):
        strip_private(c)
    return node


# ---------- вывод ----------

def print_cands(cands, form, top, show_all):
    if not cands:
        print("Разбиений без исключений с подходящими размерами групп не найдено → лист «без правила» (образ).")
        return
    for i, c in enumerate(cands[:top], 1):
        sizes = "/".join(str(len(g)) for g in c.groups)
        print(f"\n#{i:<2} оценка {c.score:.2f}  сложность {c.cost:.2f}  [{c.kind}]  {sizes}")
        for t, g in zip(c.tests, c.groups):
            names = ", ".join(e[form] for e in g)
            if not show_all and len(names) > 160:
                names = names[:157] + "…"
            print(f"    • {M.describe(t)} ({len(g)}): {names}")


def load_elements(path):
    d = M.load(path)
    if isinstance(d, list):
        d = {"title": os.path.basename(os.path.dirname(os.path.abspath(path))), "elements": d}
    for i, e in enumerate(d["elements"], 1):
        e["id"] = str(e.get("id", i))
    return d


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("input", help="элементы.json или дерево.json")
    ap.add_argument("--form", choices=["lat", "rus"], default="lat")
    ap.add_argument("--top", type=int, default=12)
    ap.add_argument("--path", help="код узла в дереве (1.2) — анализировать только его элементы")
    ap.add_argument("--ids", help="анализировать только эти id через запятую")
    ap.add_argument("--min-frac", type=float, default=0.1, help="мин. доля элементов в группе (по умолч. 0.1)")
    ap.add_argument("--all", action="store_true", help="печатать составы групп полностью")
    ap.add_argument("--draft", help="записать черновик деревьев в этот файл")
    ap.add_argument("--lookahead", type=int, default=4, help="сколько лучших вариантов сравнивать вглубь (0 — жадно)")
    ap.add_argument("--force", action="store_true", help="перезаписать существующие деревья")
    a = ap.parse_args()

    data = load_elements(a.input)

    if a.draft:
        if os.path.exists(a.draft) and not a.force:
            existing = M.load(a.draft)
            if existing.get("trees"):
                sys.exit(f"{a.draft} уже содержит деревья — добавьте --force, чтобы перезаписать")
        out = {k: v for k, v in data.items() if k != "trees"}
        out["trees"] = {}
        for form in ("lat", "rus"):
            els = M.tree_elements(data, form)
            if len(els) < 2:
                continue
            root = strip_private(build(els, form, a.min_frac, a.lookahead))
            out["trees"][form] = {"formula": {"code": M.count_code(root, els, form), "abbr": "", "phrase": ""},
                                  "root": root}
            print(f"Черновик «{M.FORM_NAMES[form]}»: код {out['trees'][form]['formula']['code']}")
        M.save(a.draft, out)
        print(f"Записано: {a.draft}\nДальше: python3 tools/verify.py {a.draft} --write")
        return

    els = M.tree_elements(data, a.form)
    if a.path:
        tree = data["trees"][a.form]["root"]
        for code, node, group in M.walk(tree, els, a.form):
            if code == a.path:
                els = group
                break
        else:
            sys.exit(f"Узел {a.path} не найден")
    if a.ids:
        want = set(a.ids.split(","))
        els = [e for e in els if e["id"] in want]
    print(f"Форма: {M.FORM_NAMES[a.form]}, элементов: {len(els)}, мин. размер группы: {min_size_for(len(els), a.min_frac)}")
    print_cands(ranked(els, a.form, a.min_frac), a.form, a.top, a.all)


if __name__ == "__main__":
    main()
