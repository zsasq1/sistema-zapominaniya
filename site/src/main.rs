//! «Карты запоминания» — сайт на Rust (Leptos → WebAssembly).
//!
//! Каждая тема — дерево из 2–3 групп на уровень. Карта раскрывается слева направо:
//! нажатие на группу открывает её ветки справа, у конечной группы справа появляются термины.
//! Режимы: «Карта» (всё видно), «Вспомнить» (термины скрыты), «Карточки» (повторение по ошибкам).
//! Данные вшиваются при сборке: build.rs читает все `<тема>/дерево.json`.

use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

// ---------- данные из дерево.json ----------

#[derive(Deserialize)]
struct RawTopic {
    folder: String,
    data: RawData,
}

#[derive(Deserialize)]
struct RawData {
    title: Option<String>,
    slug: Option<String>,
    source: Option<String>,
    elements: Vec<RawElement>,
    #[serde(default)]
    trees: BTreeMap<String, Tree>,
}

#[derive(Deserialize)]
struct RawElement {
    id: Value,
    lat: Option<String>,
    rus: Option<String>,
    def: Option<String>,
}

#[derive(Deserialize)]
struct Tree {
    root: Node,
    formula: Option<Formula>,
}

#[derive(Deserialize, Default, Clone)]
struct Formula {
    code: Option<String>,
    abbr: Option<String>,
    phrase: Option<String>,
}

#[derive(Deserialize)]
struct Node {
    label: Option<String>,
    rule: Option<Value>,
    anchor: Option<String>,
    image: Option<String>,
    note: Option<String>,
    #[serde(default)]
    items: Vec<Value>,
    #[serde(default)]
    children: Vec<Node>,
    no_rule: Option<bool>,
}

// ---------- подготовленные темы ----------

struct El {
    id: String,
    lat: String,
    rus: String,
    def: String,
}

impl El {
    /// Термин на языке дерева (если его нет — на другом языке).
    fn term(&self, form: &str) -> &str {
        let (a, b) = if form == "lat" { (&self.lat, &self.rus) } else { (&self.rus, &self.lat) };
        if a.is_empty() { b } else { a }
    }
    /// Перевод на другой язык (пусто, если перевода нет).
    fn other(&self, form: &str) -> &str {
        let (a, b) = if form == "lat" { (&self.lat, &self.rus) } else { (&self.rus, &self.lat) };
        if a.is_empty() { "" } else { b }
    }
}

struct Path {
    labels: Vec<String>,
    anchor: String,
    code: String,
}

struct TreeView {
    form: String,
    tree: Tree,
    paths: HashMap<String, Path>,
    leaves: usize,
    depth: usize,
}

struct Topic {
    slug: String,
    title: String,
    source: String,
    els: Vec<El>,
    idx: HashMap<String, usize>,
    trees: Vec<TreeView>,
}

fn sval(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn child_code(code: &str, i: usize) -> String {
    if code.is_empty() { (i + 1).to_string() } else { format!("{code}.{}", i + 1) }
}

fn count(n: &Node) -> usize {
    if n.children.is_empty() { n.items.len() } else { n.children.iter().map(count).sum() }
}

fn rule_text(n: &Node) -> Option<String> {
    match &n.rule {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn all_codes(n: &Node, code: &str, out: &mut HashSet<String>) {
    out.insert(code.to_string());
    for (i, c) in n.children.iter().enumerate() {
        all_codes(c, &child_code(code, i), out);
    }
}

#[allow(clippy::too_many_arguments)]
fn walk(n: &Node, code: &str, labels: &mut Vec<String>, out: &mut HashMap<String, Path>, leaves: &mut usize, depth: &mut usize, d: usize) {
    if n.children.is_empty() {
        *leaves += 1;
        *depth = (*depth).max(d);
        for it in &n.items {
            out.insert(sval(it), Path { labels: labels.clone(), anchor: n.anchor.clone().unwrap_or_default(), code: code.to_string() });
        }
        return;
    }
    for (i, c) in n.children.iter().enumerate() {
        let cc = child_code(code, i);
        labels.push(c.label.clone().unwrap_or_else(|| cc.clone()));
        walk(c, &cc, labels, out, leaves, depth, d + 1);
        labels.pop();
    }
}

fn translit(s: &str) -> String {
    const RU: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
    const EN: [&str; 33] = ["a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
        "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya"];
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if let Some(i) = RU.chars().position(|r| r == c) {
            out.push_str(EN[i]);
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() { "tema".into() } else { t }
}

fn build(raw: RawTopic) -> Topic {
    let d = raw.data;
    let els: Vec<El> = d
        .elements
        .iter()
        .map(|e| El {
            id: sval(&e.id),
            lat: e.lat.clone().unwrap_or_default(),
            rus: e.rus.clone().unwrap_or_default(),
            def: e.def.clone().unwrap_or_default(),
        })
        .collect();
    let idx = els.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    let trees = d
        .trees
        .into_iter()
        .map(|(form, tree)| {
            let (mut paths, mut leaves, mut depth) = (HashMap::new(), 0, 0);
            walk(&tree.root, "", &mut Vec::new(), &mut paths, &mut leaves, &mut depth, 0);
            TreeView { form, tree, paths, leaves, depth }
        })
        .collect();
    Topic {
        slug: d.slug.unwrap_or_else(|| translit(&raw.folder)),
        title: d.title.unwrap_or_else(|| raw.folder.clone()),
        source: d.source.unwrap_or_default(),
        els,
        idx,
        trees,
    }
}

fn topics() -> &'static [Topic] {
    static T: OnceLock<Vec<Topic>> = OnceLock::new();
    T.get_or_init(|| {
        let raw: Vec<RawTopic> = serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/topics.json"))).unwrap_or_default();
        raw.into_iter().map(build).filter(|t| !t.trees.is_empty()).collect()
    })
}

fn prefix(form: &str) -> &'static str {
    if form == "lat" { "Л" } else { "Р" }
}

fn form_name(form: &str) -> &'static str {
    if form == "lat" { "Латынь" } else { "Русский" }
}

fn plural(n: usize, one: &str, few: &str, many: &str) -> String {
    let (m10, m100) = (n % 10, n % 100);
    let w = if m10 == 1 && m100 != 11 {
        one
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        few
    } else {
        many
    };
    format!("{n} {w}")
}

// ---------- ошибки (хранятся в браузере) ----------

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn errors_key(slug: &str) -> String {
    format!("karta-oshibki:{slug}")
}

fn load_errors(slug: &str) -> HashMap<String, u32> {
    storage()
        .and_then(|s| s.get_item(&errors_key(slug)).ok().flatten())
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

fn save_errors(slug: &str, e: &HashMap<String, u32>) {
    if let (Some(s), Ok(v)) = (storage(), serde_json::to_string(e)) {
        let _ = s.set_item(&errors_key(slug), &v);
    }
}

/// «Знал» — вес термина −1, «не знал» — +3 (не больше 10). Слабые термины выпадают чаще.
fn mark(errors: RwSignal<HashMap<String, u32>>, id: &str, knew: bool) {
    errors.update(|e| {
        let w = e.entry(id.to_string()).or_insert(0);
        *w = if knew { w.saturating_sub(1) } else { (*w + 3).min(10) };
        if *w == 0 {
            e.remove(id);
        }
    });
}

fn pick(topic: &Topic, e: &HashMap<String, u32>, prev: Option<usize>) -> usize {
    let n = topic.els.len();
    if n <= 1 {
        return 0;
    }
    let w: Vec<f64> = topic
        .els
        .iter()
        .enumerate()
        .map(|(i, el)| if Some(i) == prev { 0.0 } else { 1.0 + 3.0 * f64::from(*e.get(&el.id).unwrap_or(&0)) })
        .collect();
    let mut r = js_sys::Math::random() * w.iter().sum::<f64>();
    for (i, x) in w.iter().enumerate() {
        if r < *x {
            return i;
        }
        r -= x;
    }
    if prev == Some(0) { 1 } else { 0 }
}

// ---------- маршруты: #/ , #/<тема>, #/<тема>/vspomnit, #/<тема>/kartochki ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Map,
    Recall,
    Cards,
}

fn hash_now() -> String {
    web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default()
}

fn parse_route(h: &str) -> (String, Mode) {
    let s = h.trim_start_matches('#').trim_matches('/');
    let mut it = s.split('/');
    let slug = it.next().unwrap_or("").to_string();
    let mode = match it.next() {
        Some("vspomnit") => Mode::Recall,
        Some("kartochki") => Mode::Cards,
        _ => Mode::Map,
    };
    (slug, mode)
}

fn mode_href(slug: &str, m: Mode) -> String {
    match m {
        Mode::Map => format!("#/{slug}"),
        Mode::Recall => format!("#/{slug}/vspomnit"),
        Mode::Cards => format!("#/{slug}/kartochki"),
    }
}

fn set_title(t: &str) {
    if let Some(d) = web_sys::window().and_then(|w| w.document()) {
        d.set_title(t);
    }
}

#[component]
fn App() -> impl IntoView {
    let hash = RwSignal::new(hash_now());
    let handle = window_event_listener(leptos::ev::hashchange, move |_| hash.set(hash_now()));
    std::mem::forget(handle);
    let slug = Memo::new(move |_| parse_route(&hash.get()).0);
    let mode = Memo::new(move |_| parse_route(&hash.get()).1);
    Effect::new(move |_| {
        slug.track();
        mode.track();
        if let Some(w) = web_sys::window() {
            w.scroll_to_with_x_and_y(0.0, 0.0);
        }
    });
    move || {
        let s = slug.get();
        match topics().iter().find(|t| !s.is_empty() && t.slug == s) {
            Some(t) => {
                set_title(&format!("{} — карта", t.title));
                view! { <TopicPage topic=t mode=mode /> }.into_any()
            }
            None => {
                set_title("Карты запоминания");
                view! { <Home /> }.into_any()
            }
        }
    }
}

// ---------- главная ----------

#[component]
fn Home() -> impl IntoView {
    view! {
        <div class="wrap">
            <header class="hero">
                <p class="eyebrow">"Система запоминания"</p>
                <h1>"Карты знаний"</h1>
                <p class="lead">
                    "Каждая тема — дерево. Оно раскрывается слева направо: нажмите на группу, и справа появятся её 2–3 ветки, а в конце — сами термины. Правила проверены на всех терминах, исключений нет."
                </p>
            </header>
            <main class="topics">{topics().iter().map(topic_card).collect_view()}</main>
            <footer class="foot">"Отметки «не знал» сохраняются в этом браузере."</footer>
        </div>
    }
}

fn topic_card(t: &'static Topic) -> impl IntoView {
    let tv = &t.trees[0];
    let f = tv.tree.formula.clone().unwrap_or_default();
    let meta = format!(
        "{} · {} · глубина {}",
        plural(t.els.len(), "термин", "термина", "терминов"),
        plural(tv.leaves, "группа", "группы", "групп"),
        tv.depth
    );
    view! {
        <article class="topic">
            <h2><a href=mode_href(&t.slug, Mode::Map)>{t.title.clone()}</a></h2>
            <p class="meta">{meta}</p>
            {f.phrase.map(|p| view! { <p class="phrase">{p}</p> })}
            <div class="links">
                <a class="btn primary" href=mode_href(&t.slug, Mode::Map)>"Открыть карту"</a>
                <a class="btn" href=format!("{}/shpargalka.pdf", t.slug) target="_blank">"Шпаргалка A4"</a>
                <a class="btn" href=format!("{}/kartochki.pdf", t.slug) target="_blank">"Карточки для печати"</a>
            </div>
        </article>
    }
}

// ---------- страница темы ----------

#[derive(Clone, Copy)]
struct Ctx {
    topic: &'static Topic,
    mode: Memo<Mode>,
    form: RwSignal<usize>,
    open: RwSignal<HashSet<String>>,
    active: RwSignal<Option<String>>,
    revealed: RwSignal<HashSet<String>>,
    errors: RwSignal<HashMap<String, u32>>,
}

#[component]
fn TopicPage(topic: &'static Topic, mode: Memo<Mode>) -> impl IntoView {
    let ctx = Ctx {
        topic,
        mode,
        form: RwSignal::new(0),
        open: RwSignal::new(HashSet::from([String::new()])),
        active: RwSignal::new(None),
        revealed: RwSignal::new(HashSet::new()),
        errors: RwSignal::new(load_errors(&topic.slug)),
    };
    Effect::new(move |_| ctx.errors.with(|e| save_errors(&topic.slug, e)));
    Effect::new(move |_| {
        mode.track();
        ctx.revealed.set(HashSet::new());
        ctx.active.set(None);
    });
    let slug = topic.slug.clone();
    let tab = move |m: Mode, text: &'static str| {
        view! { <a class="tab" class:on=move || mode.get() == m href=mode_href(&slug, m)>{text}</a> }
    };
    let langs = (topic.trees.len() > 1).then(|| {
        view! {
            <div class="seg" role="group" aria-label="Язык терминов">
                {topic
                    .trees
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        view! {
                            <button class:on=move || ctx.form.get() == i on:click=move |_| ctx.form.set(i)>
                                {form_name(&t.form)}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        }
    });
    let formula = move || {
        let tv = &topic.trees[ctx.form.get()];
        let f = tv.tree.formula.clone().unwrap_or_default();
        let note = tv.tree.root.note.clone();
        let summary = f.phrase.clone().unwrap_or_else(|| "Формула дерева".into());
        view! {
            <details class="formula">
                <summary>
                    <span class="fphrase">{summary}</span>
                </summary>
                <div class="fbody">
                    {f.code.map(|c| view! { <span class="fcode" title="Сколько терминов в каждой группе">{c}</span> })}
                    {f.abbr.map(|a| view! { <span class="fabbr">{a}</span> })}
                    {note.map(|n| view! { <span class="fnote">{n}</span> })}
                </div>
            </details>
        }
    };
    let is_cards = Memo::new(move |_| mode.get() == Mode::Cards);
    let body = move || {
        if is_cards.get() {
            view! { <Cards ctx=ctx /> }.into_any()
        } else {
            map_view(ctx).into_any()
        }
    };
    let sub = format!(
        "{}{}",
        plural(topic.els.len(), "термин", "термина", "терминов"),
        if topic.source.is_empty() { String::new() } else { format!(" · {}", topic.source) }
    );
    view! {
        <div class="page">
            <header class="bar">
                <a class="back" href="#/">"← Все темы"</a>
                <div class="title">
                    <h1>{topic.title.clone()}</h1>
                    <p class="sub">{sub}</p>
                </div>
                <div class="controls">
                    <nav class="tabs" aria-label="Режим">
                        {tab(Mode::Map, "Карта")}
                        {tab(Mode::Recall, "Вспомнить")}
                        {tab(Mode::Cards, "Карточки")}
                    </nav>
                    {langs}
                </div>
            </header>
            {formula}
            {body}
        </div>
    }
}

// ---------- карта слева направо ----------

fn map_view(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    let expand_all = move |_| {
        let mut s = HashSet::new();
        all_codes(&topic.trees[ctx.form.get_untracked()].tree.root, "", &mut s);
        ctx.open.set(s);
    };
    let collapse = move |_| ctx.open.set(HashSet::from([String::new()]));
    let hint = move || {
        if ctx.mode.get() == Mode::Recall {
            "Термины скрыты. Откройте группу, вспомните термины и нажмите «?», чтобы проверить себя."
        } else {
            "Нажмите на группу — справа раскроются её ветки. Нажмите на термин — появится описание."
        }
    };
    view! {
        <div class="tools">
            <button class="btn small" on:click=expand_all>"Раскрыть всё"</button>
            <button class="btn small" on:click=collapse>"Свернуть"</button>
            <span class="hint">{hint}</span>
        </div>
        <div class="map">
            {move || {
                let f = ctx.form.get();
                branch(ctx, &topic.trees[f].tree.root, String::new())
            }}
        </div>
    }
}

fn branch(ctx: Ctx, node: &'static Node, code: String) -> AnyView {
    let topic = ctx.topic;
    let leaf = node.children.is_empty();
    let root = code.is_empty();
    let key = code.clone();
    let is_open = Memo::new(move |_| ctx.open.with(|s| s.contains(&key)));
    let key2 = code.clone();
    let toggle = move |ev: leptos::ev::MouseEvent| {
        let mut opened = false;
        ctx.open.update(|s| {
            if !s.remove(&key2) {
                s.insert(key2.clone());
                opened = true;
            }
        });
        // после открытия ветки прокручиваются в видимую часть карты; на телефоне — к левому краю экрана
        if opened && !key2.is_empty() {
            if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                request_animation_frame(move || {
                    let narrow = web_sys::window()
                        .and_then(|w| w.inner_width().ok())
                        .and_then(|v| v.as_f64())
                        .is_some_and(|w| w < 700.0);
                    let target = el.next_element_sibling().unwrap_or(el);
                    let pos = if narrow { web_sys::ScrollLogicalPosition::Start } else { web_sys::ScrollLogicalPosition::Nearest };
                    let opts = web_sys::ScrollIntoViewOptions::new();
                    opts.set_behavior(web_sys::ScrollBehavior::Smooth);
                    opts.set_block(pos);
                    opts.set_inline(pos);
                    target.scroll_into_view_with_scroll_into_view_options(&opts);
                });
            }
        }
    };
    let form = topic.trees[ctx.form.get_untracked()].form.clone();
    let label = if root { "Все термины".to_string() } else { node.label.clone().unwrap_or_default() };
    let tag = format!("{}{}", prefix(&form), code);
    let rule = if leaf { None } else { rule_text(node) };
    let image = node.image.clone();
    let weak = leaf.then(|| {
        let ids: Vec<String> = node.items.iter().map(sval).collect();
        Memo::new(move |_| ctx.errors.with(|e| ids.iter().filter(|i| e.contains_key(*i)).count()))
    });
    let class = format!("node {}{}", if leaf { "leaf" } else { "inner" }, if root { " root" } else { "" });
    let card = view! {
        <button class=class class:open=move || is_open.get() on:click=toggle aria-expanded=move || is_open.get().to_string()>
            <span class="head">
                <span class="lbl">{label}</span>
                <span class="cnt">{count(node)}</span>
            </span>
            {node.anchor.clone().map(|a| view! { <span class="anc">{a}</span> })}
            {rule.map(|r| view! { <span class="rule">{r}</span> })}
            {node.no_rule.unwrap_or(false).then(|| view! { <span class="badge">"без правила"</span> })}
            {move || {
                (leaf && is_open.get()).then(|| image.clone().map(|i| view! { <span class="img">{i}</span> }))
            }}
            {weak.map(|w| {
                move || {
                    let n = w.get();
                    (n > 0).then(|| view! { <span class="weak">{format!("слабых: {n}")}</span> })
                }
            })}
            <span class="foot-row">
                <span class="tag">{tag}</span>
                <span class="chev" aria-hidden="true">{move || if is_open.get() { "‹" } else { "›" }}</span>
            </span>
        </button>
    };
    let kids = move || {
        is_open.get().then(|| if leaf { terms_view(ctx, node) } else { kids_view(ctx, node, &code) })
    };
    view! { <div class="row">{card}{kids}</div> }.into_any()
}

fn kids_view(ctx: Ctx, node: &'static Node, code: &str) -> AnyView {
    view! {
        <div class="kids">
            {node.children.iter().enumerate().map(|(i, c)| branch(ctx, c, child_code(code, i))).collect_view()}
        </div>
    }
    .into_any()
}

fn terms_view(ctx: Ctx, node: &'static Node) -> AnyView {
    let topic = ctx.topic;
    view! {
        <div class="kids terms">
            {node.items.iter().filter_map(|v| topic.idx.get(&sval(v)).map(|&i| term_view(ctx, i))).collect_view()}
        </div>
    }
    .into_any()
}

fn term_view(ctx: Ctx, i: usize) -> AnyView {
    let topic = ctx.topic;
    let el: &'static El = &topic.els[i];
    let form = topic.trees[ctx.form.get_untracked()].form.clone();
    let main = el.term(&form).to_string();
    let other = el.other(&form).to_string();
    let id = el.id.clone();
    let hidden = {
        let id = id.clone();
        Memo::new(move |_| ctx.mode.get() == Mode::Recall && !ctx.revealed.with(|s| s.contains(&id)))
    };
    let active = {
        let id = id.clone();
        Memo::new(move |_| ctx.active.with(|a| a.as_deref() == Some(id.as_str())))
    };
    let errs = {
        let id = id.clone();
        Memo::new(move |_| ctx.errors.with(|e| e.get(&id).copied().unwrap_or(0)))
    };
    let click = {
        let id = id.clone();
        move |_| {
            if hidden.get_untracked() {
                ctx.revealed.update(|s| {
                    s.insert(id.clone());
                });
                ctx.active.set(Some(id.clone()));
            } else {
                ctx.active.update(|a| *a = if a.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) });
            }
        }
    };
    let face = move || {
        if hidden.get() {
            view! {
                <span class="q">"?"</span>
                <span class="qhint">"вспомните и нажмите"</span>
            }
            .into_any()
        } else {
            let o = other.clone();
            view! {
                <span class="tmain">{main.clone()}</span>
                {(!o.is_empty()).then(|| view! { <span class="tother">{o}</span> })}
            }
            .into_any()
        }
    };
    let judge = move || {
        (ctx.mode.get() == Mode::Recall && !hidden.get()).then(|| {
            let (a, b) = (id.clone(), id.clone());
            view! {
                <div class="judge">
                    <button class="ok" on:click=move |_| { mark(ctx.errors, &a, true); ctx.active.set(None); }>"✓ вспомнил"</button>
                    <button class="no" on:click=move |_| { mark(ctx.errors, &b, false); ctx.active.set(None); }>"✗ не вспомнил"</button>
                </div>
            }
        })
    };
    view! {
        <div class="row">
            <div class="term" class:hidden=move || hidden.get() class:weakterm=move || { errs.get() > 0 }>
                <button class="term-btn" on:click=click>{face}</button>
                {move || (active.get() && !hidden.get() && !el.def.is_empty()).then(|| view! { <div class="def">{el.def.clone()}</div> })}
                {judge}
            </div>
        </div>
    }
    .into_any()
}

// ---------- карточки: повторение по ошибкам ----------

#[component]
fn Cards(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    let cur = RwSignal::new(pick(topic, &ctx.errors.get_untracked(), None));
    let shown = RwSignal::new(false);
    let reverse = RwSignal::new(false);
    let right = RwSignal::new(0u32);
    let wrong = RwSignal::new(0u32);
    let answer = move |knew: bool| {
        let i = cur.get_untracked();
        mark(ctx.errors, &topic.els[i].id, knew);
        if knew { right.update(|n| *n += 1) } else { wrong.update(|n| *n += 1) }
        shown.set(false);
        cur.set(pick(topic, &ctx.errors.get_untracked(), Some(i)));
    };
    let weak = Memo::new(move |_| ctx.errors.with(|e| e.len()));
    let reset = move |_| {
        let ok = web_sys::window()
            .and_then(|w| w.confirm_with_message("Сбросить все отметки «не знал» по этой теме?").ok())
            .unwrap_or(false);
        if ok {
            ctx.errors.set(HashMap::new());
        }
    };
    let card = move || {
        let el: &'static El = &topic.els[cur.get()];
        let tv = &topic.trees[ctx.form.get()];
        let form = tv.form.clone();
        let rev = reverse.get() && !el.def.is_empty();
        let question = if rev { el.def.clone() } else { el.term(&form).to_string() };
        let ask = if rev { "Какой это термин?" } else { "Что это и в какой группе?" };
        let path = tv.paths.get(&el.id).map(|p| {
            (format!("{}{}", prefix(&form), p.code), p.labels.join(" → "), p.anchor.clone())
        });
        let other = el.other(&form).to_string();
        let ans = shown.get().then(|| {
            view! {
                <div class="flash-a">
                    {if rev {
                        view! {
                            <p class="flash-term">{el.term(&form).to_string()}</p>
                            {(!other.is_empty()).then(|| view! { <p class="flash-other">{other.clone()}</p> })}
                        }
                        .into_any()
                    } else {
                        view! {
                            {(!other.is_empty()).then(|| view! { <p class="flash-other">{other.clone()}</p> })}
                            {(!el.def.is_empty()).then(|| view! { <p class="flash-def">{el.def.clone()}</p> })}
                        }
                        .into_any()
                    }}
                    {path.map(|(code, labels, anchor)| {
                        view! {
                            <p class="flash-path">
                                <span class="tag">{code}</span>
                                " "
                                {labels}
                                {(!anchor.is_empty()).then(|| view! { <span class="anc">{format!(" · {anchor}")}</span> })}
                            </p>
                        }
                    })}
                </div>
            }
        });
        view! {
            <p class="flash-kind">{ask}</p>
            <p class=if rev { "flash-q small" } else { "flash-q" }>{question}</p>
            {ans}
        }
    };
    let actions = move || {
        if shown.get() {
            view! {
                <button class="btn no" on:click=move |_| answer(false)>"✗ Не знал"</button>
                <button class="btn ok" on:click=move |_| answer(true)>"✓ Знал"</button>
            }
            .into_any()
        } else {
            view! { <button class="btn primary" on:click=move |_| shown.set(true)>"Показать ответ"</button> }.into_any()
        }
    };
    view! {
        <div class="cards">
            <div class="cards-top">
                <div class="seg" role="group" aria-label="Направление">
                    <button class:on=move || !reverse.get() on:click=move |_| { reverse.set(false); shown.set(false); }>
                        "термин → ответ"
                    </button>
                    <button class:on=move || reverse.get() on:click=move |_| { reverse.set(true); shown.set(false); }>
                        "описание → термин"
                    </button>
                </div>
                <span class="score">
                    {move || format!("✓ {}   ✗ {}   слабых: {}", right.get(), wrong.get(), weak.get())}
                </span>
            </div>
            <div class="flash">{card}</div>
            <div class="flash-actions">{actions}</div>
            <p class="cards-foot">
                "Термины, которые вы не знали, выпадают чаще. "
                <button class="link" on:click=reset>"Сбросить отметки"</button>
            </p>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    if let Some(b) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("boot")) {
        b.remove();
    }
    leptos::mount::mount_to_body(App);
}
