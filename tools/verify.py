#!/usr/bin/env python3
"""Проверка дерева запоминания: каждый элемент ровно в одной группе, ноль исключений.

    python3 tools/verify.py <тема>/дерево.json            — только проверить
    python3 tools/verify.py <тема>/дерево.json --write    — проверить и вписать в файл
                                                            вычисленные items / count / code

Ошибки (код выхода 1): пересечения групп, элементы вне групп, не 2–3 ребёнка, пустая группа,
неверные заявленные items/count/формула, дубли id.
Предупреждения: лист больше 5 без пометки no_rule, лист меньше 3.
Подсказки: нет якоря / образа / расшифровки (key) / аббревиатуры / фразы.
key листа — {id элемента: часть мнемоники}, например {"13": "Ти"}: id обязан быть из этого листа.
"""
import argparse
import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import memlib as M  # noqa: E402

LEAF_MIN, LEAF_MAX = 3, 5


def check_tree(data, form, write):
    errors, warns, hints = [], [], []
    tree = data["trees"][form]
    root = tree["root"]
    els = M.tree_elements(data, form)
    p = M.TREE_PREFIX.get(form, form)
    leaves = 0

    def rec(node, group, code):
        nonlocal leaves
        where = f"{p}{code or ' (корень)'}"
        ch = node.get("children")
        if ch:
            if len(ch) not in (2, 3):
                errors.append(f"{where}: {len(ch)} групп — нужно 2 или 3")
            for c in ch:
                if not c.get("test"):
                    errors.append(f"{where}: у группы {c.get('label', '?')!r} нет правила test")
                    return
            groups, problems = M.partition(ch, group, form)
            errors.extend(f"{where}: {x}" for x in problems)
            if not node.get("rule"):
                hints.append(f"{where}: нет текста правила (rule)")
            for i, (c, g) in enumerate(zip(ch, groups), 1):
                ccode = f"{code}.{i}" if code else str(i)
                if not g:
                    errors.append(f"{p}{ccode}: пустая группа")
                if write and not c.get("label"):
                    c["label"] = M.describe(c["test"])
                rec(c, g, ccode)
        else:
            leaves += 1
            if len(group) > LEAF_MAX and not node.get("no_rule"):
                warns.append(f"{where}: лист из {len(group)} — разделить дальше или пометить no_rule")
            if len(group) < LEAF_MIN and len(els) >= LEAF_MIN:
                warns.append(f"{where}: лист из {len(group)} — меньше {LEAF_MIN}")
            ids = [e["id"] for e in group]
            if "items" in node and not write and sorted(map(str, node["items"])) != sorted(ids):
                errors.append(f"{where}: заявлены items {node['items']}, а по правилам выходит {ids}")
            if write:
                node["items"] = ids
            key = node.get("key") or {}
            stray = [k for k in key if k not in set(map(str, ids))]
            if stray:
                errors.append(f"{where}: расшифровка (key) называет элементы не из этой группы: {stray}")
            missing = [i for i in ids if str(i) not in key]
            if code and missing:
                hints.append(f"{where}: нет расшифровки мнемоники (key) для {missing}")
            if node.get("no_rule") and not node.get("image"):
                hints.append(f"{where}: лист «без правила» — нужен образ (image)")
        if "count" in node and not write and node["count"] != len(group):
            errors.append(f"{where}: заявлено {node['count']} элементов, по правилам {len(group)}")
        if write:
            node["count"] = len(group)
            node["code"] = code
        if code and not node.get("anchor"):
            hints.append(f"{where}: нет якоря (anchor)")
        if code and not node.get("image"):
            hints.append(f"{where}: нет образа (image)")

    rec(root, els, "")
    f = tree.setdefault("formula", {})
    code = M.count_code(root, els, form)
    if write:
        f["code"] = code
    elif f.get("code") and f["code"] != code:
        errors.append(f"{p}: формула-код {f['code']!r}, а по дереву {code!r}")
    for k, name in (("abbr", "аббревиатуры"), ("phrase", "фразы")):
        if not f.get(k):
            hints.append(f"{p}: нет {name} в формуле")
    return errors, warns, hints, len(els), leaves, code


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("tree")
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--quiet", action="store_true", help="не печатать подсказки")
    a = ap.parse_args()
    data = M.load(a.tree)

    total_err = 0
    ids = [str(e["id"]) for e in data["elements"]]
    dup = sorted({i for i in ids if ids.count(i) > 1})
    if dup:
        print(f"ОШИБКА: повторяются id элементов: {dup}")
        total_err += len(dup)
    for e in data["elements"]:
        e["id"] = str(e["id"])

    for form in data.get("trees", {}):
        errors, warns, hints, n, leaves, code = check_tree(data, form, a.write)
        missing = [e["id"] for e in data["elements"] if not (e.get(form) or "").strip()]
        print(f"\n=== Дерево «{M.FORM_NAMES.get(form, form)}»: {n} элементов, {leaves} листьев, код {code}")
        if missing:
            print(f"  нет формы {form!r} у элементов {missing} — они не входят в это дерево")
        for x in errors:
            print("  ОШИБКА:", x)
        for x in warns:
            print("  внимание:", x)
        if not a.quiet:
            for x in hints:
                print("  подсказка:", x)
        if not errors:
            print("  ✓ каждый элемент ровно в одной группе, исключений нет")
        total_err += len(errors)

    if a.write and not total_err:
        M.save(a.tree, data)
        print(f"\nЗаписано: {a.tree}")
    elif a.write:
        print("\nФайл НЕ записан — сначала исправьте ошибки.")
    print("\nИТОГ:", "ошибок нет" if not total_err else f"ошибок: {total_err}")
    sys.exit(1 if total_err else 0)


if __name__ == "__main__":
    main()
