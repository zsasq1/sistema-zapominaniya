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
    /// картинки-образы: код узла → файл и подпись
    #[serde(default)]
    pics: HashMap<String, Pic>,
}

#[derive(Deserialize)]
struct Pic {
    file: String,
    alt: String,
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
    /// расшифровка аббревиатуры: [кусок, что значит]
    #[serde(default)]
    abbr_key: Vec<(String, String)>,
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
    /// расшифровка мнемоники листа: id элемента → его часть мнемоники («Ти», «Б — козы»),
    /// в порядке самой мнемоники (serde_json с preserve_order сохраняет порядок)
    #[serde(default)]
    key: serde_json::Map<String, Value>,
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
    /// часть мнемоники, которая указывает на этот термин
    cue: String,
    /// образ (сценка) конечной группы
    image: String,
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
    pics: HashMap<String, Pic>,
}

impl Topic {
    /// картинка группы: (адрес, подпись); файлы лежат на сайте в <slug>/pics/
    fn pic(&self, code: &str) -> Option<(String, String)> {
        self.pics.get(code).map(|p| (format!("{}/pics/{}.svg", self.slug, p.file), p.alt.clone()))
    }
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

/// «Лозунг»: объяснение → («Лозунг», объяснение)
fn split_phrase(p: &str) -> (String, Option<String>) {
    let p = p.trim();
    if p.starts_with('«') {
        if let Some(end) = p.find('»') {
            let (head, rest) = p.split_at(end + '»'.len_utf8());
            let rest = rest.trim_start_matches([':', ' ', '—']).trim();
            return (head.to_string(), (!rest.is_empty()).then(|| rest.to_string()));
        }
    }
    (p.to_string(), None)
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
            let id = sval(it);
            let cue = n.key.get(&id).map(sval).unwrap_or_default();
            out.insert(
                id,
                Path {
                    labels: labels.clone(),
                    anchor: n.anchor.clone().unwrap_or_default(),
                    code: code.to_string(),
                    cue,
                    image: n.image.clone().unwrap_or_default(),
                },
            );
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
        pics: raw.pics,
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

impl Mode {
    fn index(self) -> usize {
        match self {
            Mode::Map => 0,
            Mode::Recall => 1,
            Mode::Cards => 2,
        }
    }
}

const MODES: [(Mode, &str); 3] = [(Mode::Map, "Карта"), (Mode::Recall, "Вспомнить"), (Mode::Cards, "Карточки")];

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

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// После перехода на другую тему фокус — на заголовок (для чтения с экрана и клавиатуры).
fn focus_heading() {
    request_animation_frame(|| {
        if let Some(h) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(".phead h1").ok().flatten())
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = h.focus();
        }
    });
}

// ---------- значки (контуры в стиле Lucide, 24×24) ----------

const I_CHEVRON: &[&str] = &["m9 18 6-6-6-6"];
const I_LEFT: &[&str] = &["m15 18-6-6 6-6"];
const I_DOWN: &[&str] = &["m6 9 6 6 6-6"];
const I_MAP: &[&str] = &[
    "M14.106 5.553a2 2 0 0 0 1.788 0l3.659-1.83A1 1 0 0 1 21 4.619v12.764a1 1 0 0 1-.553.894l-4.553 2.277a2 2 0 0 1-1.788 0l-4.212-2.106a2 2 0 0 0-1.788 0l-3.659 1.83A1 1 0 0 1 3 19.381V6.618a1 1 0 0 1 .553-.894l4.553-2.277a2 2 0 0 1 1.788 0z",
    "M15 5.764v15",
    "M9 3.236v15",
];
const I_EYE_OFF: &[&str] = &[
    "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49",
    "M14.084 14.158a3 3 0 0 1-4.242-4.242",
    "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
    "m2 2 20 20",
];
const I_LAYERS: &[&str] = &[
    "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z",
    "M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12",
    "M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17",
];
const I_CHECK: &[&str] = &["M20 6 9 17l-5-5"];
const I_X: &[&str] = &["M18 6 6 18", "m6 6 12 12"];
const I_FILE: &[&str] = &["M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z", "M14 2v4a2 2 0 0 0 2 2h4"];
const I_RESET: &[&str] = &["M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8", "M3 3v5h5"];
const I_EXPAND: &[&str] = &["m7 15 5 5 5-5", "m7 9 5-5 5 5"];
const I_COLLAPSE: &[&str] = &["m7 20 5-5 5 5", "m7 4 5 5 5-5"];
const I_BULB: &[&str] = &[
    "M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5",
    "M9 18h6",
    "M10 22h4",
];
const I_EYE: &[&str] = &[
    "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0",
    "M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
];

fn icon(paths: &'static [&'static str]) -> impl IntoView {
    view! {
        <svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {paths.iter().map(|d| view! { <path d=*d /> }).collect_view()}
        </svg>
    }
}

#[component]
fn App() -> impl IntoView {
    let hash = RwSignal::new(hash_now());
    let handle = window_event_listener(leptos::ev::hashchange, move |_| hash.set(hash_now()));
    std::mem::forget(handle);
    let slug = Memo::new(move |_| parse_route(&hash.get()).0);
    let mode = Memo::new(move |_| parse_route(&hash.get()).1);
    Effect::new(move |prev: Option<String>| {
        let s = slug.get();
        if prev.is_some() {
            if let Some(w) = web_sys::window() {
                w.scroll_to_with_x_and_y(0.0, 0.0);
            }
            if !s.is_empty() {
                focus_heading();
            }
        }
        s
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
                <h1>"Карты знаний"</h1>
                <p class="lead">
                    "Каждая тема — дерево. Группа делится на 2–3 ветки по признаку, который можно проверить, и без исключений. Раскрывайте его слева направо и запоминайте по мнемоникам."
                </p>
            </header>
            <ul class="modes" aria-label="Режимы">
                <li>
                    {icon(I_MAP)}
                    <b>"Карта"</b>
                    <span>"Как устроена тема и как запомнить каждую группу."</span>
                </li>
                <li>
                    {icon(I_EYE_OFF)}
                    <b>"Вспомнить"</b>
                    <span>"Термины скрыты: вспоминаете по подсказке и отмечаете себя."</span>
                </li>
                <li>
                    {icon(I_LAYERS)}
                    <b>"Карточки"</b>
                    <span>"Повторение: то, что не знали, выпадает чаще."</span>
                </li>
            </ul>
            <section class="topics" aria-labelledby="topics-h">
                <h2 id="topics-h" class="sect">"Темы"</h2>
                {topics().iter().map(topic_card).collect_view()}
            </section>
            <footer class="foot">"Отметки «не знал» хранятся только в этом браузере."</footer>
        </div>
    }
}

fn topic_card(t: &'static Topic) -> impl IntoView {
    let tv = &t.trees[0];
    let f = tv.tree.formula.clone().unwrap_or_default();
    let (slogan, _) = split_phrase(f.phrase.as_deref().unwrap_or(""));
    let weak = load_errors(&t.slug).len();
    let meta = format!(
        "{} · {} · {}",
        plural(t.els.len(), "термин", "термина", "терминов"),
        plural(tv.leaves, "группа", "группы", "групп"),
        plural(tv.depth, "уровень", "уровня", "уровней")
    );
    view! {
        <article class="topic">
            <div class="topic-head">
                <h3><a href=mode_href(&t.slug, Mode::Map)>{t.title.clone()}</a></h3>
                {(weak > 0).then(|| view! { <span class="chip weak">{format!("слабых: {weak}")}</span> })}
            </div>
            <p class="meta">{meta}</p>
            {(!slogan.is_empty()).then(|| view! { <p class="slogan">{icon(I_BULB)}<span>{slogan}</span></p> })}
            <div class="links">
                <a class="btn primary" href=mode_href(&t.slug, Mode::Map)>"Открыть"</a>
                <a class="link" href=format!("{}/shpargalka.pdf", t.slug) target="_blank">{icon(I_FILE)} "Шпаргалка A4"</a>
                <a class="link" href=format!("{}/kartochki.pdf", t.slug) target="_blank">{icon(I_FILE)} "Карточки для печати"</a>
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
    /// отметки текущей проверки «Вспомнить»: id → вспомнил ли
    judged: RwSignal<HashMap<String, bool>>,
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
        judged: RwSignal::new(HashMap::new()),
        errors: RwSignal::new(load_errors(&topic.slug)),
    };
    Effect::new(move |_| ctx.errors.with(|e| save_errors(&topic.slug, e)));
    Effect::new(move |_| {
        mode.track();
        ctx.revealed.set(HashSet::new());
        ctx.judged.set(HashMap::new());
        ctx.active.set(None);
    });

    // режимы — сегментированный переключатель: бегунок сдвигается transform-ом под выбранный пункт
    let slug = topic.slug.clone();
    let links = MODES
        .iter()
        .map(|&(m, text)| {
            view! {
                <a class="seg-item" href=mode_href(&slug, m) aria-current=move || (mode.get() == m).then_some("page")>
                    {text}
                </a>
            }
        })
        .collect_view();
    let thumb = move || format!("transform: translateX({}%)", mode.get().index() * 100);

    let langs = (topic.trees.len() > 1).then(|| {
        view! {
            <div class="seg" role="group" aria-label="Язык терминов" style=format!("--n:{}", topic.trees.len())>
                <span class="thumb" aria-hidden="true" style=move || format!("transform: translateX({}%)", ctx.form.get() * 100)></span>
                {topic
                    .trees
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        view! {
                            <button class="seg-item" class:on=move || ctx.form.get() == i aria-pressed=move || (ctx.form.get() == i).to_string() on:click=move |_| ctx.form.set(i)>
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
        let (slogan, explain) = split_phrase(f.phrase.as_deref().unwrap_or(""));
        let akey = f.abbr_key.clone();
        view! {
            <details class="formula">
                <summary>
                    <span class="f-ic">{icon(I_BULB)}</span>
                    <span class="fsum">
                        <b>"Как запомнить тему"</b>
                        {(!slogan.is_empty()).then(|| view! { <span class="fphrase">{slogan.clone()}</span> })}
                    </span>
                    <span class="f-chev">{icon(I_DOWN)}</span>
                </summary>
                <div class="fbody">
                    {explain.map(|e| view! { <p class="fexpl">{e}</p> })}
                    {f.abbr.map(|a| {
                        view! {
                            <div class="fsec">
                                <p class="flab">"Сокращение"</p>
                                <p class="fabbr">{a}</p>
                                {(!akey.is_empty()).then(|| {
                                    view! {
                                        <dl class="akey">
                                            {akey.iter().map(|(k, v)| view! { <div><dt>{k.clone()}</dt><dd>{v.clone()}</dd></div> }).collect_view()}
                                        </dl>
                                    }
                                })}
                            </div>
                        }
                    })}
                    {f.code.map(|c| {
                        view! {
                            <div class="fsec">
                                <p class="flab">"Числа"</p>
                                <p class="fcode">{c}</p>
                                <p class="fnote">"Сколько терминов в группе; в скобках — на какие группы она делится дальше."</p>
                            </div>
                        }
                    })}
                    {note.map(|n| view! { <p class="fnote">{n}</p> })}
                </div>
            </details>
        }
    };
    let is_cards = Memo::new(move |_| mode.get() == Mode::Cards);
    let body = move || {
        if is_cards.get() {
            view! { <div class="swap"><Cards ctx=ctx /></div> }.into_any()
        } else {
            view! { <div class="swap">{map_view(ctx)}</div> }.into_any()
        }
    };
    let sub = format!(
        "{}{}",
        plural(topic.els.len(), "термин", "термина", "терминов"),
        if topic.source.is_empty() { String::new() } else { format!(" · {}", topic.source) }
    );
    view! {
        <div class="page">
            <header class="nav">
                <a class="back" href="#/" aria-label="Все темы">{icon(I_LEFT)}<span class="back-t">"Темы"</span></a>
                <nav class="seg tabs" aria-label="Режим" style="--n:3">
                    <span class="thumb" aria-hidden="true" style=thumb></span>
                    {links}
                </nav>
                <span class="nav-end" aria-hidden="true"></span>
            </header>
            <section class="phead">
                <h1 tabindex="-1">{topic.title.clone()}</h1>
                <p class="sub">{sub}</p>
                <div class="phead-row">
                    {langs}
                    <a class="link" href=format!("{}/shpargalka.pdf", topic.slug) target="_blank">{icon(I_FILE)} "Шпаргалка"</a>
                    <a class="link" href=format!("{}/kartochki.pdf", topic.slug) target="_blank">{icon(I_FILE)} "Карточки PDF"</a>
                </div>
            </section>
            <div class="formula-wrap">{formula}</div>
            <main>{body}</main>
        </div>
    }
}

// ---------- карта слева направо ----------

fn map_view(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    let total = topic.els.len();
    let recall = Memo::new(move |_| ctx.mode.get() == Mode::Recall);
    let expand_all = move |_| {
        let mut s = HashSet::new();
        all_codes(&topic.trees[ctx.form.get_untracked()].tree.root, "", &mut s);
        ctx.open.set(s);
    };
    let collapse = move |_| ctx.open.set(HashSet::from([String::new()]));
    let stats = Memo::new(move |_| ctx.judged.with(|j| (j.len(), j.values().filter(|v| **v).count())));
    let restart = move |_| {
        ctx.judged.set(HashMap::new());
        ctx.revealed.set(HashSet::new());
        ctx.active.set(None);
    };
    let hint = move || {
        if recall.get() {
            "Термины скрыты. Вспомните каждый по жёлтой подсказке и нажмите на карточку, чтобы проверить себя."
        } else {
            "Нажмите на группу — справа раскроются её ветки. «Вопрос к термину» делит группу: задайте его термину, и ответ покажет, в какую ветку справа он попадает. Жёлтая метка у термина — его часть мнемоники."
        }
    };
    let progress = move || {
        recall.get().then(|| {
            view! {
                <div class="progress-row">
                    <div
                        class="progress"
                        role="progressbar"
                        aria-label="Отмечено терминов"
                        aria-valuemin="0"
                        aria-valuemax=total.to_string()
                        aria-valuenow=move || stats.get().0.to_string()
                    >
                        <div
                            class="fill"
                            style=move || format!("transform: scaleX({:.4})", stats.get().0 as f64 / total.max(1) as f64)
                        ></div>
                    </div>
                    <span class="pstat" aria-live="polite">
                        {move || {
                            let (n, ok) = stats.get();
                            format!("Отмечено {n} из {total} · вспомнили {ok}")
                        }}
                    </span>
                    <button class="tbtn" on:click=restart>{icon(I_RESET)} "Заново"</button>
                </div>
            }
        })
    };
    view! {
        <div class="tools">
            <button class="tbtn" on:click=expand_all>{icon(I_EXPAND)} "Раскрыть всё"</button>
            <button class="tbtn" on:click=collapse>{icon(I_COLLAPSE)} "Свернуть"</button>
            <span class="legend">
                <span class="sw inner" aria-hidden="true"></span>
                "делится дальше"
                <span class="sw leaf" aria-hidden="true"></span>
                "конечная группа"
            </span>
        </div>
        {progress}
        <p class="hint">{hint}</p>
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
        // открытые ветки прокручиваются в видимую часть карты; на телефоне — к левому краю экрана
        if opened && !key2.is_empty() {
            if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                request_animation_frame(move || {
                    let narrow = web_sys::window()
                        .and_then(|w| w.inner_width().ok())
                        .and_then(|v| v.as_f64())
                        .is_some_and(|w| w < 700.0);
                    let target = el.parent_element().and_then(|p| p.next_element_sibling()).unwrap_or(el);
                    let pos = if narrow { web_sys::ScrollLogicalPosition::Start } else { web_sys::ScrollLogicalPosition::Nearest };
                    let opts = web_sys::ScrollIntoViewOptions::new();
                    opts.set_behavior(if reduced_motion() { web_sys::ScrollBehavior::Auto } else { web_sys::ScrollBehavior::Smooth });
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
    let pic = topic.pic(&code);
    let weak = leaf.then(|| {
        let ids: Vec<String> = node.items.iter().map(sval).collect();
        Memo::new(move |_| ctx.errors.with(|e| ids.iter().filter(|i| e.contains_key(*i)).count()))
    });
    let class = format!("node {}{}", if leaf { "leaf" } else { "inner" }, if root { " root" } else { "" });
    let ncol = if pic.is_some() { "ncol has-pic" } else { "ncol" };
    let card = view! {
        <button class=class class:open=move || is_open.get() on:click=toggle aria-expanded=move || is_open.get().to_string()>
            <span class="head">
                <span class="lbl">{label}</span>
                <span class="cnt">{count(node)}</span>
            </span>
            {node.anchor.clone().map(|a| view! { <span class="anc">{a}</span> })}
            {rule.map(|r| {
                view! {
                    <span class="rule" title="Задайте этот вопрос термину: ответ — это ветка справа, в которую он попадает">
                        <span class="rule-h">"Вопрос к термину"</span>
                        {r}
                    </span>
                }
            })}
            {node.no_rule.unwrap_or(false).then(|| view! { <span class="badge">"без правила"</span> })}
            {weak.map(|w| {
                move || {
                    let n = w.get();
                    (n > 0).then(|| view! { <span class="weak">{format!("слабых: {n}")}</span> })
                }
            })}
            <span class="foot-row">
                <span class="tag">{tag}</span>
                <span class="chev">{icon(I_CHEVRON)}</span>
            </span>
        </button>
    };
    let kids = move || {
        is_open.get().then(|| if leaf { terms_view(ctx, node) } else { kids_view(ctx, node, &code) })
    };
    // в «Вспомнить» образ прячется за кнопкой «Подсказка»: он называет термины.
    // Режим читается через свой Memo узла — так эффект не переживает удалённую карту при смене режима.
    let hint = RwSignal::new(false);
    let hide = Memo::new(move |_| ctx.mode.get() == Mode::Recall && !hint.get());
    let mnemo = move || {
        let img = image.clone()?;
        if !is_open.get() {
            return None;
        }
        if hide.get() {
            return Some(
                view! {
                    <button class="hint-btn" on:click=move |_| hint.set(true)>
                        {icon(I_BULB)} "Подсказка"
                    </button>
                }
                .into_any(),
            );
        }
        Some(
            view! {
                <div class="mnemo">
                    <p class="mn-h">{icon(I_BULB)} "Как запомнить"</p>
                    {pic.clone().map(|(src, alt)| pic_view(src, alt))}
                    <p class="mn-img">{img}</p>
                </div>
            }
            .into_any(),
        )
    };
    view! { <div class="row"><div class=ncol>{card}{mnemo}</div>{kids}</div> }.into_any()
}

/// поясняющая картинка; место под неё занято заранее (aspect-ratio), поэтому раскрытие не прыгает
fn pic_view(src: String, alt: String) -> impl IntoView {
    view! {
        <figure class="pic">
            <img src=src alt=alt.clone() title=alt width="320" height="200" loading="lazy" decoding="async"/>
        </figure>
    }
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
    // термины идут в порядке мнемоники (Ч-С-Т-Б), остальные — следом
    let mut ids: Vec<String> = node.key.keys().filter(|k| node.items.iter().any(|v| sval(v) == **k)).cloned().collect();
    ids.extend(node.items.iter().map(sval).filter(|i| !node.key.contains_key(i)));
    view! {
        <div class="kids terms">
            {ids.iter().filter_map(|id| topic.idx.get(id).map(|&i| term_view(ctx, i))).collect_view()}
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
    let cue = topic.trees[ctx.form.get_untracked()].paths.get(&id).map(|p| p.cue.clone()).unwrap_or_default();
    let hidden = {
        let id = id.clone();
        Memo::new(move |_| ctx.mode.get() == Mode::Recall && !ctx.revealed.with(|s| s.contains(&id)))
    };
    let active = {
        let id = id.clone();
        Memo::new(move |_| ctx.active.with(|a| a.as_deref() == Some(id.as_str())))
    };
    let judged = {
        let id = id.clone();
        Memo::new(move |_| ctx.judged.with(|j| j.get(&id).copied()))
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
            let c = cue.clone();
            view! {
                <span class="qrow">
                    <span class="q">"?"</span>
                    {(!c.is_empty()).then(|| view! { <span class="cue" title="часть мнемоники">{c.clone()}</span> })}
                </span>
                <span class="qhint">"Нажмите, чтобы проверить"</span>
            }
            .into_any()
        } else {
            let o = other.clone();
            let c = cue.clone();
            view! {
                {(!c.is_empty()).then(|| view! { <span class="cue" title="часть мнемоники">{c.clone()}</span> })}
                <span class="tmain">
                    {move || judged.get().map(|k| view! { <span class=if k { "st got" } else { "st missed" }>{icon(if k { I_CHECK } else { I_X })}</span> })}
                    {main.clone()}
                </span>
                {(!o.is_empty()).then(|| view! { <span class="tother">{o}</span> })}
            }
            .into_any()
        }
    };
    let judge = move || {
        let show = ctx.mode.get() == Mode::Recall && !hidden.get() && (active.get() || judged.get().is_none());
        show.then(|| {
            let (a, b) = (id.clone(), id.clone());
            let set = move |id: &str, knew: bool| {
                let prev = ctx.judged.with_untracked(|j| j.get(id).copied());
                if prev != Some(knew) {
                    mark(ctx.errors, id, knew);
                }
                ctx.judged.update(|j| {
                    j.insert(id.to_string(), knew);
                });
                ctx.active.set(None);
            };
            view! {
                <div class="judge">
                    <button class="ok" aria-pressed=move || (judged.get() == Some(true)).to_string() on:click=move |_| set(&a, true)>
                        {icon(I_CHECK)} "вспомнил"
                    </button>
                    <button class="no" aria-pressed=move || (judged.get() == Some(false)).to_string() on:click=move |_| set(&b, false)>
                        {icon(I_X)} "нет"
                    </button>
                </div>
            }
        })
    };
    view! {
        <div class="row">
            <div
                class="term"
                class:hidden=move || hidden.get()
                class:weakterm=move || { errs.get() > 0 && judged.get().is_none() }
                class:got=move || judged.get() == Some(true)
                class:missed=move || judged.get() == Some(false)
            >
                <button class="term-btn" on:click=click aria-expanded=move || (active.get() && !hidden.get()).to_string()>
                    {face}
                </button>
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
    // клавиши: пробел — показать ответ, ← / 1 — не знал, → / 2 — знал
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || ev.repeat() {
            return;
        }
        let on_control = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|e| matches!(e.tag_name().as_str(), "BUTTON" | "A" | "INPUT" | "SUMMARY"));
        let k = ev.key();
        if !shown.get_untracked() {
            if k == " " && !on_control {
                ev.prevent_default();
                shown.set(true);
            }
        } else if k == "ArrowLeft" || k == "1" {
            ev.prevent_default();
            answer(false);
        } else if k == "ArrowRight" || k == "2" {
            ev.prevent_default();
            answer(true);
        }
    });
    on_cleanup(move || keys.remove());

    let weak = Memo::new(move |_| ctx.errors.with(|e| e.len()));
    let reset = move |_| {
        let ok = web_sys::window()
            .and_then(|w| w.confirm_with_message("Сбросить все отметки «не знал» по этой теме?").ok())
            .unwrap_or(false);
        if ok {
            ctx.errors.set(HashMap::new());
        }
    };
    let face = move || {
        let el: &'static El = &topic.els[cur.get()];
        let form = topic.trees[ctx.form.get()].form.clone();
        let rev = reverse.get() && !el.def.is_empty();
        let question = if rev { el.def.clone() } else { el.term(&form).to_string() };
        let ask = if rev { "Какой это термин?" } else { "Что это и в какой группе?" };
        view! {
            <div class="flash-face">
                <p class="flash-kind">{ask}</p>
                <p class=if rev { "flash-q small" } else { "flash-q" }>{question}</p>
            </div>
        }
    };
    let ans = move || {
        shown.get().then(|| {
            let el: &'static El = &topic.els[cur.get()];
            let tv = &topic.trees[ctx.form.get()];
            let form = tv.form.clone();
            let rev = reverse.get_untracked() && !el.def.is_empty();
            let other = el.other(&form).to_string();
            let path = tv.paths.get(&el.id).map(|p| (format!("{}{}", prefix(&form), p.code), p.labels.join(" → ")));
            let mn = tv.paths.get(&el.id).map(|p| (p.cue.clone(), p.anchor.clone(), p.image.clone()));
            let pic = tv.paths.get(&el.id).and_then(|p| topic.pic(&p.code));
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
                    {path.map(|(code, labels)| {
                        view! {
                            <p class="flash-path">
                                <span class="tag">{code}</span>
                                " "
                                {labels}
                            </p>
                        }
                    })}
                    {mn.map(|(cue, anchor, image)| {
                        view! {
                            <div class="mnemo flash-mn">
                                <p class="mn-h">{icon(I_BULB)} "Как запомнить"</p>
                                {(!anchor.is_empty()).then(|| {
                                    view! {
                                        <p class="mn-key">
                                            {(!cue.is_empty()).then(|| view! { <span class="cue">{cue.clone()}</span> " — из " })}
                                            <b>{format!("«{anchor}»")}</b>
                                        </p>
                                    }
                                })}
                                {pic.clone().map(|(src, alt)| pic_view(src, alt))}
                                {(!image.is_empty()).then(|| view! { <p class="mn-img">{image.clone()}</p> })}
                            </div>
                        }
                    })}
                </div>
            }
        })
    };
    let actions = move || {
        if shown.get() {
            view! {
                <button class="btn no" on:click=move |_| answer(false)>{icon(I_X)} "Не знал"</button>
                <button class="btn ok" on:click=move |_| answer(true)>{icon(I_CHECK)} "Знал"</button>
            }
            .into_any()
        } else {
            view! { <button class="btn primary" on:click=move |_| shown.set(true)>{icon(I_EYE)} "Показать ответ"</button> }.into_any()
        }
    };
    view! {
        <div class="cards">
            <div class="cards-top">
                <div class="seg" role="group" aria-label="Направление" style="--n:2">
                    <span class="thumb" aria-hidden="true" style=move || format!("transform: translateX({}%)", if reverse.get() { 100 } else { 0 })></span>
                    <button class="seg-item" class:on=move || !reverse.get() aria-pressed=move || (!reverse.get()).to_string() on:click=move |_| { reverse.set(false); shown.set(false); }>
                        "Термин → ответ"
                    </button>
                    <button class="seg-item" class:on=move || reverse.get() aria-pressed=move || reverse.get().to_string() on:click=move |_| { reverse.set(true); shown.set(false); }>
                        "Описание → термин"
                    </button>
                </div>
                <p class="score" aria-live="polite">
                    <span class="s-ok">{icon(I_CHECK)} {move || right.get()}</span>
                    <span class="s-no">{icon(I_X)} {move || wrong.get()}</span>
                    <span>{move || format!("слабых: {}", weak.get())}</span>
                </p>
            </div>
            <div class="flash">
                {face}
                {ans}
            </div>
            <div class="flash-actions">{actions}</div>
            <p class="keys">"Клавиши: пробел — показать ответ · ← не знал · → знал"</p>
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
