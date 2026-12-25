//! «Карты запоминания» — сайт на Rust (Leptos → WebAssembly).
//!
//! Каждая тема — дерево из 2–3 групп на уровень. Карта раскрывается слева направо:
//! нажатие на группу открывает её ветки справа, у конечной группы справа появляются термины.
//! Режимы: «Учить» (занятие собирается само, learn.rs), «Карта», «Вспомнить», «Карточки»,
//! а у тем с типами препаратов ещё «Разбор» и «Тест». Сроки повторений считает memory.rs, меню — menu.rs, фотографии — photo.rs.
//! Данные вшиваются при сборке: build.rs читает все `<тема>/дерево.json`.

use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

mod learn;
mod memory;
mod menu;
mod photo;
use memory::{Grade, Memory};
use photo::{group_shots, term_shots, Photo, Photos};

// ---------- данные из дерево.json ----------

#[derive(Deserialize)]
struct RawTopic {
    folder: String,
    data: RawData,
    /// настоящие фотографии: <тема>/картинки/фото.json
    #[serde(default)]
    photos: Photos,
}

#[derive(Deserialize)]
struct RawData {
    title: Option<String>,
    slug: Option<String>,
    source: Option<String>,
    elements: Vec<RawElement>,
    #[serde(default)]
    trees: BTreeMap<String, Tree>,
    /// "site": false — тема не показывается на сайте (например, контрольный пример)
    site: Option<bool>,
    /// типы препаратов для «Алгоритма характеристики»: общее для всей группы
    #[serde(default)]
    classes: BTreeMap<String, Class>,
    /// план устного ответа: названия пунктов; сами ответы — в поле ans у терминов
    #[serde(default)]
    plan: Vec<String>,
}

/// Источник: название и адрес.
#[derive(Deserialize)]
struct Link {
    name: String,
    url: String,
}

/// Карточка типа (класса): то, что учится один раз на всю группу —
/// назначение, состав, принцип получения, шаблон иммунитета, общее применение.
#[derive(Deserialize, Default)]
struct Class {
    title: String,
    #[serde(default)]
    def: String,
    #[serde(default)]
    purpose: String,
    /// коротко: активное начало (для тестов)
    #[serde(default)]
    active: String,
    #[serde(default)]
    composition: String,
    #[serde(default)]
    production: Vec<String>,
    /// шаблон: «приобретённого, искусственного, …, {x}, активного»; {x} — слово препарата
    #[serde(default)]
    immunity: String,
    #[serde(default)]
    application: String,
    #[serde(default)]
    numbers: Vec<String>,
    #[serde(default)]
    src: String,
}

/// Особенности препарата по алгоритму (общее — в Class).
#[derive(Deserialize, Default)]
struct Ch {
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    composition: String,
    #[serde(default)]
    production: String,
    #[serde(default)]
    application: String,
    /// слово для шаблона иммунитета: «противостафилококкового»
    #[serde(default)]
    x: String,
    #[serde(default)]
    src: String,
}

#[derive(Deserialize)]
struct RawElement {
    id: Value,
    lat: Option<String>,
    rus: Option<String>,
    short: Option<String>,
    def: Option<String>,
    cls: Option<String>,
    ch: Option<Ch>,
    /// методика по шагам (реактивы и время), в правильном порядке
    #[serde(default)]
    steps: Vec<String>,
    /// Почему так получается: механизм одной-двумя фразами.
    #[serde(default)]
    why: String,
    /// устный ответ по плану темы (plan), пункт за пунктом
    #[serde(default)]
    ans: Vec<String>,
    /// номер экзаменационного вопроса
    q: Option<String>,
    #[serde(default)]
    srcs: Vec<Link>,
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
struct About {
    q: String,
    text: String,
    #[serde(default)]
    srcs: Vec<Link>,
}

#[derive(Deserialize)]
struct Node {
    label: Option<String>,
    rule: Option<Value>,
    anchor: Option<String>,
    image: Option<String>,
    note: Option<String>,
    /// общая характеристика группы: отдельный вопрос экзамена
    about: Option<About>,
    #[serde(default)]
    items: Vec<Value>,
    #[serde(default)]
    children: Vec<Node>,
    no_rule: Option<bool>,
    /// узел целиком одного типа: на карте показывается «Характеристика группы»
    cls: Option<String>,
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
    short: String,
    def: String,
    cls: String,
    ch: Ch,
    steps: Vec<String>,
    why: String,
    ans: Vec<String>,
    q: String,
    srcs: Vec<Link>,
}

impl El {
    /// Термин на языке дерева (если его нет — на другом языке).
    fn term(&self, form: &str) -> &str {
        let (a, b) = if form == "lat" { (&self.lat, &self.rus) } else { (&self.rus, &self.lat) };
        if a.is_empty() { b } else { a }
    }
    fn display_name(&self, form: &str) -> &str {
        if self.short.is_empty() || (form == "lat" && !self.lat.is_empty()) {
            self.term(form)
        } else {
            &self.short
        }
    }
    fn full_name(&self, form: &str) -> Option<&str> {
        let name = self.term(form);
        (!name.is_empty() && name != self.display_name(form)).then_some(name)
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
    photos: Photos,
    classes: BTreeMap<String, Class>,
    /// термины с разбором по пунктам: препараты с типом или термины с устным ответом
    with_cls: Vec<usize>,
    /// названия пунктов разбора, первый — «Название»
    points: Vec<String>,
}

impl Topic {
    fn class_of(&self, el: &El) -> Option<&Class> {
        self.classes.get(&el.cls)
    }
    /// тема разбирается по пунктам
    fn has_char(&self) -> bool {
        !self.with_cls.is_empty()
    }
    /// «Тест» составлен только для типов препаратов
    fn has_quiz(&self) -> bool {
        self.has_char() && !self.classes.is_empty()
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

fn collect_ids(n: &Node, out: &mut Vec<String>) {
    out.extend(n.items.iter().map(sval));
    n.children.iter().for_each(|c| collect_ids(c, out));
}

/// Термины листа в порядке мнемоники (Ч-С-Т-Б), остальные — следом.
fn mnemonic_order(node: &Node) -> Vec<String> {
    let mut ids: Vec<String> = node.key.keys().filter(|k| node.items.iter().any(|v| sval(v) == **k)).cloned().collect();
    ids.extend(node.items.iter().map(sval).filter(|i| !node.key.contains_key(i)));
    ids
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
        .into_iter()
        .map(|e| El {
            id: sval(&e.id),
            lat: e.lat.unwrap_or_default(),
            rus: e.rus.unwrap_or_default(),
            short: e.short.unwrap_or_default().trim().to_string(),
            def: e.def.unwrap_or_default(),
            cls: e.cls.unwrap_or_default(),
            ch: e.ch.unwrap_or_default(),
            steps: e.steps,
            why: e.why,
            ans: e.ans,
            q: e.q.unwrap_or_default(),
            srcs: e.srcs,
        })
        .collect();
    let with_cls = els.iter().enumerate().filter(|(_, e)| d.classes.contains_key(&e.cls) || !e.ans.is_empty()).map(|(i, _)| i).collect();
    let points = if d.plan.is_empty() {
        POINTS.map(String::from).to_vec()
    } else {
        std::iter::once(POINTS[0].to_string()).chain(d.plan).collect()
    };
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
        photos: raw.photos,
        classes: d.classes,
        with_cls,
        points,
    }
}

fn topics() -> &'static [Topic] {
    static T: OnceLock<Vec<Topic>> = OnceLock::new();
    T.get_or_init(|| {
        let raw: Vec<RawTopic> = serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/topics.json"))).unwrap_or_default();
        raw.into_iter().filter(|r| r.data.site != Some(false)).map(build).filter(|t| !t.trees.is_empty()).collect()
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

fn memory_key(slug: &str) -> String {
    format!("karta-pamyat:{slug}")
}

/// Память темы. Термины, отмеченные «не знал» до появления занятий, встают в очередь на сегодня.
fn load_memory(topic: &Topic) -> Memory {
    let mut m: Memory = storage()
        .and_then(|s| s.get_item(&memory_key(&topic.slug)).ok().flatten())
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let day = memory::today();
    for id in load_errors(&topic.slug).keys().filter(|id| topic.idx.contains_key(*id)) {
        m.seed_weak(id, day);
    }
    m
}

fn save_memory(slug: &str, m: &Memory) {
    if let (Some(s), Ok(v)) = (storage(), serde_json::to_string(m)) {
        let _ = s.set_item(&memory_key(slug), &v);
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
    let mut r = random() * w.iter().sum::<f64>();
    for (i, x) in w.iter().enumerate() {
        if r < *x {
            return i;
        }
        r -= x;
    }
    if prev == Some(0) { 1 } else { 0 }
}

// ---------- маршруты: #/ , #/<тема>, #/<тема>/uchit, /vspomnit, /kartochki, /razbor, /test ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// «Учить»: занятие, которое собирается само
    Learn,
    Map,
    Recall,
    Cards,
    /// «Характеристика»: препарат разбирается по алгоритму из 5 пунктов
    Char,
    /// «Тест»: выбор из вариантов
    Quiz,
}

/// Режимы темы: «Характеристика» и «Тест» — только у тем с типами препаратов.
fn topic_modes(t: &Topic) -> Vec<(Mode, &'static str, &'static [&'static str])> {
    let mut m = vec![(Mode::Learn, "Учить", I_SPARK), (Mode::Map, "Карта", I_MAP), (Mode::Recall, "Вспомнить", I_EYE_OFF), (Mode::Cards, "Карточки", I_LAYERS)];
    if t.has_char() {
        m.push((Mode::Char, if t.has_quiz() { "Разбор" } else { "Ответ" }, I_CLIPBOARD));
    }
    if t.has_quiz() {
        m.push((Mode::Quiz, "Тест", I_LIST_CHECKS));
    }
    m
}

fn hash_now() -> String {
    web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default()
}

fn parse_route(h: &str) -> (String, Mode) {
    let s = h.trim_start_matches('#').trim_matches('/');
    let mut it = s.split('/');
    let slug = it.next().unwrap_or("").to_string();
    let mode = match it.next() {
        Some("uchit") => Mode::Learn,
        Some("vspomnit") => Mode::Recall,
        Some("kartochki") => Mode::Cards,
        Some("razbor") => Mode::Char,
        Some("test") => Mode::Quiz,
        _ => Mode::Map,
    };
    (slug, mode)
}

fn mode_href(slug: &str, m: Mode) -> String {
    match m {
        Mode::Learn => format!("#/{slug}/uchit"),
        Mode::Map => format!("#/{slug}"),
        Mode::Recall => format!("#/{slug}/vspomnit"),
        Mode::Cards => format!("#/{slug}/kartochki"),
        Mode::Char => format!("#/{slug}/razbor"),
        Mode::Quiz => format!("#/{slug}/test"),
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

/// Клавиши сейчас не для карточек: зажат модификатор, автоповтор или открыто окно (меню, снимок).
/// Проверяем само окно, а не фокус: он мог остаться на странице.
fn keys_busy(ev: &web_sys::KeyboardEvent) -> bool {
    ev.ctrl_key()
        || ev.meta_key()
        || ev.alt_key()
        || ev.repeat()
        || document().query_selector("dialog[open]").ok().flatten().is_some()
}

/// После перехода на другую тему фокус — на заголовок (для чтения с экрана и клавиатуры).
fn focus_heading() {
    focus_on(".phead h1");
}

fn focus_on(selector: &'static str) {
    request_animation_frame(move || {
        if let Some(h) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(selector).ok().flatten())
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let opts = web_sys::FocusOptions::new();
            opts.set_prevent_scroll(true);
            let _ = h.focus_with_options(&opts);
        }
    });
}

// ---------- значки (контуры в стиле Lucide, 24×24) ----------

const I_CHEVRON: &[&str] = &["m9 18 6-6-6-6"];
const I_SPARK: &[&str] = &[
    "M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z",
];
const I_GRID: &[&str] = &[
    "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
    "M15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
    "M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
    "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
];
const I_BOOK: &[&str] = &["M12 7v14", "M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"];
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
const I_CLIPBOARD: &[&str] = &[
    "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z",
    "M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
    "M12 11h4",
    "M12 16h4",
    "M8 11h.01",
    "M8 16h.01",
];
const I_LIST_CHECKS: &[&str] = &["m3 17 2 2 4-4", "m3 7 2 2 4-4", "M13 6h8", "M13 12h8", "M13 18h8"];
const I_FLASK: &[&str] = &[
    "M14 2v6a2 2 0 0 0 .245.96l5.51 10.08A2 2 0 0 1 18 22H6a2 2 0 0 1-1.755-2.96l5.51-10.08A2 2 0 0 0 10 8V2",
    "M6.453 15h11.094",
    "M8.5 2h7",
];
const I_NEXT: &[&str] = &["M5 12h14", "m12 5 7 7-7 7"];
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
    provide_context(menu::MenuState(RwSignal::new(false)));
    provide_context(photo::PhotoState(RwSignal::new(None)));
    let page = move || {
        let s = slug.get();
        match topics().iter().find(|t| !s.is_empty() && t.slug == s) {
            Some(t) => {
                set_title(&format!("{} — карта", t.title));
                view! { <TopicPage topic=t mode=mode /> }.into_any()
            }
            None => {
                set_title("Карты знаний");
                view! { <Home /> }.into_any()
            }
        }
    };
    view! {
        {page}
        <menu::Menu slug=slug mode=mode />
        <photo::PhotoDialog />
    }
}

// ---------- главная ----------

#[component]
fn Home() -> impl IntoView {
    view! {
        <header class="nav home-nav"><menu::MenuButton /></header>
        <div class="wrap">
            <header class="hero">
                <h1>"Карты знаний"</h1>
            </header>
            <section class="topics" aria-labelledby="topics-h">
                <h2 id="topics-h" class="sect">"Темы"</h2>
                {topics().iter().map(topic_card).collect_view()}
            </section>
        </div>
    }
}

fn topic_card(t: &'static Topic) -> impl IntoView {
    let tv = &t.trees[0];
    let f = tv.tree.formula.clone().unwrap_or_default();
    let (slogan, _) = split_phrase(f.phrase.as_deref().unwrap_or(""));
    let mem = load_memory(t);
    let (due, left, sure, total) = (learn::due_today(t, &mem), learn::new_left(t, &mem), learn::remembered(t, &mem), t.els.len());
    let today = match (due, left) {
        (0, 0) => "На сегодня всё повторено".to_string(),
        (0, n) if n == total => "Ещё не начинали".to_string(),
        (0, n) => format!("Повторений нет · новых осталось {n}"),
        (d, _) => format!("Сегодня повторить: {d}"),
    };
    let meta = format!(
        "{} · {} · {}",
        plural(total, "термин", "термина", "терминов"),
        plural(tv.leaves, "группа", "группы", "групп"),
        plural(tv.depth, "уровень", "уровня", "уровней")
    );
    view! {
        <article class="topic">
            <h3><a href=mode_href(&t.slug, Mode::Learn)>{t.title.clone()}</a></h3>
            <p class="meta">{meta}</p>
            {(!slogan.is_empty()).then(|| view! { <p class="slogan">{icon(I_BULB)}<span>{slogan}</span></p> })}
            <div class="tmem">
                <div class="progress" role="progressbar" aria-label="Держится в памяти" aria-valuemin="0" aria-valuemax=total.to_string() aria-valuenow=sure.to_string()>
                    <div class="fill" style=format!("transform: scaleX({:.4})", sure as f64 / total.max(1) as f64)></div>
                </div>
                <p class="meta">{format!("В памяти ≈ {sure} из {total} · {today}")}</p>
            </div>
            <div class="links">
                <a class="btn primary" href=mode_href(&t.slug, Mode::Learn)>"Учить"</a>
                <a class="link" href=mode_href(&t.slug, Mode::Map)>{icon(I_MAP)} "Карта"</a>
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
    mem: RwSignal<Memory>,
    /// раскрыта вся карта сразу: без размытия, иначе сотня карточек тормозит
    bulk: RwSignal<bool>,
}

impl Ctx {
    /// Ответ из любого режима: вес ошибки и срок следующего повторения.
    fn grade(self, id: &str, g: Grade) {
        mark(self.errors, id, g != Grade::Again);
        self.mem.update(|m| m.review(id, g, memory::today()));
    }

    fn mark(self, id: &str, knew: bool) {
        self.grade(id, if knew { Grade::Good } else { Grade::Again });
    }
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
        mem: RwSignal::new(load_memory(topic)),
        bulk: RwSignal::new(false),
    };
    Effect::new(move |_| ctx.mem.with(|m| save_memory(&topic.slug, m)));
    Effect::new(move |_| ctx.errors.with(|e| save_errors(&topic.slug, e)));
    Effect::new(move |_| {
        mode.track();
        ctx.revealed.set(HashSet::new());
        ctx.judged.set(HashMap::new());
        ctx.active.set(None);
    });

    // режимы — сегментированный переключатель: бегунок сдвигается transform-ом под выбранный пункт
    // на телефоне значки расположены над подписями
    let slug = topic.slug.clone();
    let modes = topic_modes(topic);
    let n_modes = modes.len();
    let order: Vec<Mode> = modes.iter().map(|m| m.0).collect();
    let links = modes
        .into_iter()
        .map(|(m, text, ic)| {
            view! {
                <a class="seg-item" href=mode_href(&slug, m) aria-current=move || (mode.get() == m).then_some("page")>
                    {icon(ic)}
                    <span class="seg-l">{text}</span>
                </a>
            }
        })
        .collect_view();
    let mode_name = move || topic_modes(topic).into_iter().find(|m| m.0 == mode.get()).map_or("Карта", |m| m.1);
    let thumb = move || {
        let m = mode.get();
        format!("transform: translateX({}%)", order.iter().position(|x| *x == m).unwrap_or(0) * 100)
    };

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
    // карта и «Вспомнить» — одна карта; остальные режимы — свои экраны
    let screen = Memo::new(move |_| match mode.get() {
        Mode::Cards => 1,
        Mode::Char if topic.has_char() => 2,
        Mode::Quiz if topic.has_quiz() => 3,
        Mode::Learn => 4,
        _ => 0,
    });
    let body = move || match screen.get() {
        1 => view! { <div class="swap"><Cards ctx=ctx /></div> }.into_any(),
        2 => view! { <div class="swap"><Analyze ctx=ctx /></div> }.into_any(),
        3 => view! { <div class="swap"><Quiz ctx=ctx /></div> }.into_any(),
        4 => view! { <learn::Learn ctx=ctx /> }.into_any(),
        _ => view! { <div class="swap">{map_view(ctx)}</div> }.into_any(),
    };
    let sub = format!(
        "{}{}",
        plural(topic.els.len(), "термин", "термина", "терминов"),
        if topic.source.is_empty() { String::new() } else { format!(" · {}", topic.source) }
    );
    view! {
        <div class="page" class:focus=move || mode.get() == Mode::Learn>
            <header class="nav">
                <div class="nav-start">
                    <menu::MenuButton />
                    <p class="nav-t"><b>{mode_name}</b><span>{topic.title.clone()}</span></p>
                </div>
                <nav class="seg tabs" aria-label="Режим" style=format!("--n:{n_modes}")>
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
        ctx.bulk.set(true);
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
        <div class="map" class:bulk=move || ctx.bulk.get()>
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
        ctx.bulk.set(false);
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
    let shots: Vec<(&'static Photo, String)> = topic.photos.group(&code, node);
    let cls = node.cls.as_ref().and_then(|k| topic.classes.get(k));
    let weak = leaf.then(|| {
        let ids: Vec<String> = node.items.iter().map(sval).collect();
        Memo::new(move |_| ctx.errors.with(|e| ids.iter().filter(|i| e.contains_key(*i)).count()))
    });
    let mut ids = Vec::new();
    collect_ids(node, &mut ids);
    // доля группы, которая держится в памяти; пока её не учили — полоски нет
    let kept = Memo::new(move |_| {
        ctx.mem.with(|m| {
            let day = memory::today();
            ids.iter().any(|i| m.cards.contains_key(i)).then(|| ids.iter().map(|i| m.held(i, day)).sum::<f64>() / ids.len().max(1) as f64)
        })
    });
    let class = format!("node {}{}", if leaf { "leaf" } else { "inner" }, if root { " root" } else { "" });
    let ncol = if !shots.is_empty() { "ncol has-pic" } else { "ncol" };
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
            {move || kept.get().map(|k| view! {
                <span class="kept" title=format!("в памяти ≈ {:.0} %", k * 100.0)><i style=format!("transform: scaleX({k:.3})")></i></span>
            })}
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
                    {(!shots.is_empty()).then(|| group_shots(topic, shots.clone()))}
                    <p class="mn-img">{img}</p>
                </div>
            }
            .into_any(),
        )
    };
    let cls_view = move || is_open.get().then(|| cls.map(class_card)).flatten();
    // общая характеристика называет термины, поэтому видна только на карте; режим — тоже через Memo узла
    let on_map = Memo::new(move |_| ctx.mode.get() == Mode::Map);
    let about = move || {
        (is_open.get() && on_map.get()).then(|| {
            node.about.as_ref().map(|a| {
                view! {
                    <details class="quiz-explain ans about">
                        <summary>"Общая характеристика" <span class="ans-q">{format!("вопрос {}", a.q)}</span> {icon(I_DOWN)}</summary>
                        {point_text(&a.text)}
                        <p class="src">{a.srcs.iter().map(|l| view! { <a href=l.url.as_str() target="_blank" rel="noopener noreferrer">{l.name.as_str()}</a> }).collect_view()}</p>
                    </details>
                }
            })
        })
    };
    view! { <div class="row"><div class=ncol>{card}{mnemo}{cls_view}{about}</div>{kids}</div> }.into_any()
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
    let ids = mnemonic_order(node);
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
    let main = el.display_name(&form).to_string();
    let full_name = el.full_name(&form).map(str::to_string);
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
                    ctx.mark(id, knew);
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
                {move || {
                    (active.get() && !hidden.get()).then(|| {
                        view! {
                            {full_name.clone().map(|name| view! { <p class="full-name term-full-name">{name}</p> })}
                            {if topic.class_of(el).is_some() {
                                Some(view! { <div class="def char-def">{char_view(topic, el, 1)}</div> }.into_any())
                            } else {
                                (!el.def.is_empty()).then(|| view! { <div class="def">{el.def.clone()}</div> }.into_any())
                            }}
                            {steps_view(el)}
                            {why_view(el)}
                            {term_shots(topic, &el.id)}
                            {answer_view(topic, el)}
                        }
                    })
                }}
                {judge}
            </div>
        </div>
    }
    .into_any()
}

// ---------- алгоритм характеристики: 1 название, 2 назначение, 3 состав, 4 получение, 5 применение ----------

const POINTS: [&str; 5] = [
    "Название",
    "Назначение",
    "Состав",
    "Способ получения",
    "Практическое применение",
];

/// Шаблон иммунитета группы с подставленным словом препарата.
fn fill_immunity(tpl: &str, x: &str) -> String {
    let x = x.trim();
    if !tpl.contains("{x}") {
        return tpl.to_string();
    }
    if x.is_empty() || x.starts_with("не ") {
        tpl.replace(", {x}", "").replace("{x}, ", "").replace("{x}", "")
    } else {
        tpl.replace("{x}", x)
    }
}

/// Индивидуальная формулировка, если она заполнена.
fn own(s: &str) -> Option<&str> {
    let text = s.trim();
    let lower = text.to_lowercase();
    (!text.is_empty()
        && !lower.starts_with("как у класса")
        && !lower.starts_with("как у группы")
        && !lower.starts_with("как в группе")).then_some(text)
}

fn immunity_of(c: &Class, el: &El) -> Option<String> {
    (!c.immunity.is_empty()).then(|| fill_immunity(&c.immunity, &el.ch.x))
}

fn point_text(text: &str) -> impl IntoView {
    let text = if text.trim().is_empty() { "В учебных данных не указано." } else { text };
    view! { <p class="pt-text">{text.to_string()}</p> }
}

fn production_points(points: &'static [String]) -> AnyView {
    match points {
        [] => point_text("").into_any(),
        [point] => point_text(point).into_any(),
        _ => view! {
            <ul class="production-points">
                {points.iter().map(|point| view! { <li>{point.as_str()}</li> }).collect_view()}
            </ul>
        }.into_any(),
    }
}

fn name_detail(el: &'static El, form: &str) -> impl IntoView {
    el.full_name(form).map(|name| view! { <p class="full-name">{name}</p> })
}

fn source_view(source: &'static str) -> Option<AnyView> {
    let mut remaining = source.trim();
    if remaining.is_empty() {
        return None;
    }

    let mut parts = Vec::new();
    while let Some(start) = remaining.find("https://") {
        let label = remaining[..start].trim_end().trim_end_matches(':').trim();
        let url_and_rest = &remaining[start..];
        let end = url_and_rest.find(char::is_whitespace).unwrap_or(url_and_rest.len());
        let url = &url_and_rest[..end];
        remaining = url_and_rest[end..].trim();

        let label = if let Some((prefix, citation)) = label.split_once("табл. ") {
            if let Some((table, name)) = citation.split_once(". ") {
                parts.push(view! { <span>{format!("{prefix}табл. {table}")}</span> }.into_any());
                name
            } else {
                label
            }
        } else {
            label
        };
        let name = if label.is_empty() { "Документ" } else { label };
        parts.push(view! { <a href=url target="_blank" rel="noopener noreferrer">{name}</a> }.into_any());
    }
    if !remaining.is_empty() {
        parts.push(view! { <span>{remaining}</span> }.into_any());
    }
    Some(view! { <p class="src"><span>"Источник"</span>{parts}</p> }.into_any())
}

fn point_body(topic: &'static Topic, el: &'static El, n: usize) -> Option<AnyView> {
    if !el.ans.is_empty() && n > 0 {
        return el.ans.get(n - 1).map(|a| point_text(a).into_any());
    }
    let c = topic.class_of(el)?;
    Some(match n {
        0 => view! { {point_text(el.display_name("rus"))} {name_detail(el, "rus")} }.into_any(),
        1 => point_text(own(&el.ch.purpose).unwrap_or(&c.purpose)).into_any(),
        2 => point_text(own(&el.ch.composition).unwrap_or(&c.composition)).into_any(),
        3 => own(&el.ch.production)
            .map(|principle| point_text(principle).into_any())
            .unwrap_or_else(|| production_points(&c.production)),
        _ => view! {
            {point_text(own(&el.ch.application).unwrap_or(&c.application))}
            {immunity_of(c, el).map(|i| view! { <p class="pt-imm"><span class="pt-own-h">"Иммунитет"</span>{i}</p> })}
        }.into_any(),
    })
}

/// Номер пункта на экране. В «Разборе» первый пункт — название, в устном ответе название не считается.
fn point_no(topic: &Topic, n: usize) -> usize {
    if topic.has_quiz() { n + 1 } else { n }
}

fn char_view(topic: &'static Topic, el: &'static El, start: usize) -> AnyView {
    view! {
        <ol class="char" start=point_no(topic, start)>
            {(start..topic.points.len())
                .filter_map(|n| {
                    point_body(topic, el, n).map(|b| {
                        view! {
                            <li>
                                <span class="pt-n" aria-hidden="true">{point_no(topic, n)}</span>
                                <div class="pt-c"><p class="pt-h">{topic.points[n].as_str()}</p>{b}</div>
                            </li>
                        }
                    })
                })
                .collect_view()}
        </ol>
        {source_view(&el.ch.src)}
        {links_view(el)}
    }
    .into_any()
}

/// Источники ответа ссылками и номер вопроса.
fn links_view(el: &'static El) -> Option<AnyView> {
    (!el.srcs.is_empty()).then(|| {
        view! {
            <p class="src">
                <span>{if el.srcs.len() == 1 { "Источник" } else { "Источники" }}</span>
                {el.srcs.iter().map(|l| view! { <a href=l.url.as_str() target="_blank" rel="noopener noreferrer">{l.name.as_str()}</a> }).collect_view()}
            </p>
        }
        .into_any()
    })
}

/// Устный ответ по плану: свёрнут, чтобы не заслонять главное.
fn answer_view(topic: &'static Topic, el: &'static El) -> Option<AnyView> {
    (!el.ans.is_empty()).then(|| {
        let q = (!el.q.is_empty()).then(|| view! { <span class="ans-q">{format!("вопрос {}", el.q)}</span> });
        view! {
            <details class="quiz-explain ans">
                <summary>"Ответ по плану" {q} {icon(I_DOWN)}</summary>
                {char_view(topic, el, 1)}
            </details>
        }
        .into_any()
    })
}

/// «Характеристика группы» под карточкой узла на карте.
fn class_card(c: &'static Class) -> AnyView {
    let imm = fill_immunity(&c.immunity, "противо…");
    view! {
        <details class="cls">
            <summary>
                <span class="cls-ic">{icon(I_FLASK)}</span>
                <span class="cls-t"><b>"Характеристика группы"</b><span>{c.title.clone()}</span></span>
                <span class="f-chev">{icon(I_DOWN)}</span>
            </summary>
            <div class="cls-body">
                {(!c.def.is_empty()).then(|| view! { <p class="cls-def">{c.def.clone()}</p> })}
                {(!c.purpose.is_empty()).then(|| view! {
                    <div class="cls-sec"><p class="pt-h">"2 · Назначение"</p>{point_text(&c.purpose)}</div>
                })}
                {(!c.composition.is_empty()).then(|| view! {
                    <div class="cls-sec"><p class="pt-h">"3 · Состав"</p>{point_text(&c.composition)}</div>
                })}
                {(!c.production.is_empty()).then(|| view! {
                    <div class="cls-sec">
                        <p class="pt-h">"4 · Способ получения"</p>
                        {production_points(&c.production)}
                    </div>
                })}
                {(!c.application.is_empty() || !c.immunity.is_empty()).then(|| view! {
                    <div class="cls-sec">
                        <p class="pt-h">"5 · Практическое применение"</p>
                        {(!c.application.is_empty()).then(|| point_text(&c.application))}
                        {(!c.immunity.is_empty()).then(|| view! { <p class="pt-imm"><span class="pt-own-h">"Иммунитет"</span>{imm.clone()}</p> })}
                    </div>
                })}
                {(!c.numbers.is_empty()).then(|| {
                    view! {
                        <div class="cls-sec">
                            <p class="pt-h">"Числа"</p>
                            <ul class="nums">{c.numbers.iter().map(|x| view! { <li>{x.clone()}</li> }).collect_view()}</ul>
                        </div>
                    }
                })}
                {source_view(&c.src)}
            </div>
        </details>
    }
    .into_any()
}

/// Случайное число 0…1. В тестах браузера нет — там простой генератор.
#[cfg(target_arch = "wasm32")]
fn random() -> f64 {
    js_sys::Math::random()
}
#[cfg(not(target_arch = "wasm32"))]
fn random() -> f64 {
    use std::cell::Cell;
    thread_local!(static SEED: Cell<u64> = const { Cell::new(42) });
    SEED.with(|s| {
        s.set(s.get().wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407));
        (s.get() >> 33) as f64 / (1u64 << 31) as f64
    })
}

fn rnd(n: usize) -> usize {
    ((random() * n as f64) as usize).min(n.saturating_sub(1))
}

fn shuffle<T>(v: &mut [T]) {
    for i in (1..v.len()).rev() {
        v.swap(i, rnd(i + 1));
    }
}

/// Выбор препарата среди разбираемых: слабые выпадают чаще.
fn pick_char(topic: &Topic, e: &HashMap<String, u32>, prev: Option<usize>) -> usize {
    let pool = &topic.with_cls;
    let w: Vec<f64> = pool
        .iter()
        .map(|&i| if Some(i) == prev && pool.len() > 1 { 0.0 } else { 1.0 + 3.0 * f64::from(*e.get(&topic.els[i].id).unwrap_or(&0)) })
        .collect();
    let mut r = random() * w.iter().sum::<f64>();
    for (k, x) in w.iter().enumerate() {
        if r < *x {
            return pool[k];
        }
        r -= x;
    }
    pool[0]
}

fn score_view(right: RwSignal<u32>, wrong: RwSignal<u32>, weak: Memo<usize>) -> impl IntoView {
    view! {
        <p class="score" aria-live="polite">
            <span class="s-ok">{icon(I_CHECK)} {move || right.get()}</span>
            <span class="s-no">{icon(I_X)} {move || wrong.get()}</span>
            <span>{move || format!("слабых: {}", weak.get())}</span>
        </p>
    }
}

/// «Разбор»: вспоминаете пункты алгоритма по одному и отмечаете, знали ли каждый.
#[component]
fn Analyze(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    // пунктов без названия
    let len = topic.points.len() - 1;
    let oral = !topic.has_quiz();
    let cur = RwSignal::new(pick_char(topic, &ctx.errors.get_untracked(), None));
    // сколько пунктов (из 4: назначение…применение) открыто и какие отметки стоят
    let opened = RwSignal::new(0usize);
    let marks = RwSignal::new(Vec::<bool>::new());
    let full = RwSignal::new(false);
    let right = RwSignal::new(0u32);
    let wrong = RwSignal::new(0u32);
    let weak = Memo::new(move |_| ctx.errors.with(|e| e.len()));
    let reveal = move || opened.update(|n| *n = (*n + 1).min(len));
    let judge = move |k: bool| {
        if marks.with_untracked(|m| m.len()) < opened.get_untracked() {
            marks.update(|m| m.push(k));
        }
    };
    let next = move || {
        let i = cur.get_untracked();
        let all = marks.with_untracked(|m| m.iter().all(|k| *k));
        ctx.mark(&topic.els[i].id, all);
        if all { right.update(|n| *n += 1) } else { wrong.update(|n| *n += 1) }
        opened.set(0);
        marks.set(Vec::new());
        full.set(false);
        cur.set(pick_char(topic, &ctx.errors.get_untracked(), Some(i)));
    };
    // клавиши: пробел — открыть пункт / дальше, ← не знал, → знал
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if full.get_untracked() || keys_busy(&ev) {
            return;
        }
        let on_control = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|e| matches!(e.tag_name().as_str(), "BUTTON" | "A" | "INPUT" | "SUMMARY"));
        let (o, m) = (opened.get_untracked(), marks.with_untracked(|m| m.len()));
        let k = ev.key();
        if k == " " && !on_control {
            ev.prevent_default();
            if m == len { next() } else if o == m { reveal() }
        } else if o > m && (k == "ArrowLeft" || k == "1") {
            ev.prevent_default();
            judge(false);
        } else if o > m && (k == "ArrowRight" || k == "2") {
            ev.prevent_default();
            judge(true);
        }
    });
    on_cleanup(move || keys.remove());

    let list = move || {
        let el: &'static El = &topic.els[cur.get()];
        let o = opened.get();
        let ms = marks.get();
        let show_full = full.get();
        view! {
            <div class="flash-face">
                <p class="flash-kind">{if el.q.is_empty() { "1 · Название".to_string() } else { format!("Вопрос {}", el.q) }}</p>
                <h2 class="flash-q">{el.display_name("rus")}</h2>
                {name_detail(el, "rus")}
            </div>
            {if show_full {
                char_view(topic, el, 1)
            } else {
                view! { <ol class="pts" start=point_no(topic, 1)>
                {(1..=len)
                    .map(|n| {
                        let shown = n <= o;
                        let st = ms.get(n - 1).copied();
                        view! {
                            <li class="pt" class:shown=shown class:ok=st == Some(true) class:no=st == Some(false) class:next=n == o + 1 && ms.len() == o>
                                <p class="pt-head">
                                    <span class="pt-n" aria-hidden="true">{point_no(topic, n)}</span>
                                    <span class="pt-h">{topic.points[n].as_str()}</span>
                                    {st.map(|k| view! { <span class=if k { "st got" } else { "st missed" }>{icon(if k { I_CHECK } else { I_X })}</span> })}
                                </p>
                                {shown.then(|| view! { <div class="pt-body">{point_body(topic, el, n)}</div> })}
                            </li>
                        }
                    })
                    .collect_view()}
                </ol>
                {(o == len).then(|| view! { {source_view(&el.ch.src)} {links_view(el)} })}
                }.into_any()
            }}
        }
    };
    let actions = move || {
        let (o, m) = (opened.get(), marks.with(|m| m.len()));
        if m == len {
            let ok = marks.with(|m| m.iter().filter(|k| **k).count());
            view! {
                <p class="result" aria-live="polite">{format!("Вспомнили {ok} из {len}")}</p>
                <button class="btn primary" on:click=move |_| next()>{if oral { "Следующий вопрос" } else { "Следующий препарат" }} {icon(I_NEXT)}</button>
            }
            .into_any()
        } else if o > m {
            view! {
                <button class="btn no" on:click=move |_| judge(false)>{icon(I_X)} "Не знал"</button>
                <button class="btn ok" on:click=move |_| judge(true)>{icon(I_CHECK)} "Знал"</button>
            }
            .into_any()
        } else {
            view! { <button class="btn primary" on:click=move |_| reveal()>{icon(I_EYE)} {format!("Показать: {}", topic.points[o + 1])}</button> }.into_any()
        }
    };
    view! {
        <div class="cards analyze study">
            <div class="cards-top">
                <p class="cards-lead">{if oral { "Расскажите пункт вслух, как на экзамене, потом откройте его и сверьтесь." } else { "Вспомните пункт, откройте его и отметьте, знали ли." }}</p>
                {score_view(right, wrong, weak)}
            </div>
            <div class="flash">{list}</div>
            {move || (!full.get()).then(|| view! { <div class="flash-actions study-actions">{actions}</div> })}
            <button class="link analyze-toggle" aria-expanded=move || full.get().to_string() on:click=move |_| full.update(|b| *b = !*b)>
                {move || if full.get() { { if oral { "Вернуться к ответу по пунктам" } else { "Вернуться к поэтапному разбору" } } } else { { if oral { "Показать весь ответ" } else { "Показать весь разбор" } } }}
            </button>
            {move || (!full.get()).then(|| view! { <p class="keys">"Пробел — показать пункт · ← не знал · → знал"</p> })}
        </div>
    }
}

const QUIZ_LENGTH: usize = 10;
const PURPOSES: [&str; 4] = [
    "Профилактическое",
    "Лечебное",
    "Диагностическое",
    "Лечебно-профилактическое",
];

#[derive(Clone, Copy, PartialEq)]
enum QuestionKind {
    Name,
    Purpose,
    Composition,
    Application,
}

impl QuestionKind {
    fn title(self) -> &'static str {
        match self {
            Self::Name => POINTS[0],
            Self::Purpose => POINTS[1],
            Self::Composition => POINTS[2],
            Self::Application => POINTS[4],
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            Self::Name => "Какой препарат соответствует описанию?",
            Self::Purpose => "Какое назначение у препарата?",
            Self::Composition => "Что составляет активное начало?",
            Self::Application => "Какой вид искусственного иммунитета создаёт препарат?",
        }
    }
}

#[derive(Clone)]
struct Question {
    el: usize,
    kind: QuestionKind,
    context: String,
    options: Vec<String>,
    right: usize,
}

fn purpose_index(text: &str) -> Option<usize> {
    let lower = text.to_lowercase();
    let category = lower.trim_start().split(['.', ':', ';']).next().unwrap_or_default();
    if category.starts_with("лечебно-проф") || category.starts_with("профилактическо-леч") {
        return Some(3);
    }
    let diagnostic = category.starts_with("диагност") || category.starts_with("лабора");
    let preventive = category.starts_with("проф") || category.starts_with("предупреж");
    let therapeutic = category.starts_with("леч") || category.starts_with("терапевт");
    let has_prevention = category.contains(" и профил") || category.contains(" и предупр");
    let has_treatment = category.contains(" и леч") || category.contains(" и терап");
    match (diagnostic, preventive, therapeutic) {
        (true, false, false) => Some(2),
        (false, true, false) if has_treatment => Some(3),
        (false, false, true) if has_prevention => Some(3),
        (false, true, false) => Some(0),
        (false, false, true) => Some(1),
        _ => None,
    }
}

fn answer_options(
    right: &str,
    alternatives: impl Iterator<Item = String>,
) -> Option<(Vec<String>, usize)> {
    let mut options = Vec::new();
    for option in alternatives {
        if !option.trim().is_empty() && option != right && !options.contains(&option) {
            options.push(option);
        }
    }
    if options.is_empty() || right.trim().is_empty() {
        return None;
    }
    shuffle(&mut options);
    options.truncate(3);
    options.push(right.to_string());
    shuffle(&mut options);
    let index = options.iter().position(|option| option == right)?;
    Some((options, index))
}

// Не ставим рядом ответы, один из которых может быть частным случаем другого.
fn component_family(class: &str) -> &str {
    match class {
        "live_bacterial" | "probiotic" => "live_bacteria",
        "whole_bacterial" | "combined_vaccine" | "toxoid" => "whole_bacteria_or_toxoid",
        "polysaccharide" | "conjugate" | "subunit" | "recombinant"
        | "treatment_antigens" | "allergen" | "recombinant_allergen" | "skin_toxin"
        | "antigen_reagent" | "erythro_antigen" | "lipid_reagent" => "antigens",
        "serum" | "immunoglobulin" | "normal_ig" | "diagnostic_serum" | "diagnostic_ig"
        | "erythro_antibody" | "plasma" | "complement" | "hemolytic_serum" => "serum_components",
        "therapeutic_phage" | "diagnostic_phage" => "phages",
        _ => class,
    }
}

fn question_bank(topic: &Topic) -> Vec<Question> {
    use QuestionKind::*;

    let mut questions = Vec::new();
    for &i in &topic.with_cls {
        let el = &topic.els[i];
        let Some(class) = topic.class_of(el) else {
            continue;
        };
        let name = el.display_name("rus");
        let purpose = own(&el.ch.purpose).unwrap_or(&class.purpose);
        let family = component_family(&el.cls);
        let mut add = |kind, context: &str, (options, right)| {
            questions.push(Question {
                el: i,
                kind,
                context: context.to_string(),
                options,
                right,
            });
        };

        if let Some(right) = purpose_index(purpose) {
            let context = format!("{} · {}", class.active, PURPOSES[right].to_lowercase());
            let mut other_classes = HashSet::new();
            let alternatives = topic.with_cls.iter().filter_map(|&candidate| {
                let other = &topic.els[candidate];
                let other_class = topic.class_of(other)?;
                (!other_class.active.trim().is_empty()
                    && component_family(&other.cls) != family
                    && other.display_name("rus") != name
                    && other_classes.insert(&other.cls)).then(|| other.display_name("rus").to_string())
            });
            if !class.active.trim().is_empty() {
                if let Some(answers) = answer_options(name, alternatives) {
                    add(Name, &context, answers);
                }
            }

            let mut options: Vec<_> = PURPOSES.into_iter().map(str::to_string).collect();
            shuffle(&mut options);
            if let Some(correct) = options.iter().position(|option| option == PURPOSES[right]) {
                add(Purpose, name, (options, correct));
            }
        }

        let other_active = topic.classes.iter()
            .filter(|(key, _)| component_family(key) != family)
            .map(|(_, class)| class.active.clone());
        if let Some(answers) = answer_options(&class.active, other_active) {
            add(Composition, name, answers);
        }

        let immunity = class.immunity.to_lowercase();
        let kind = match (immunity.contains("активн"), immunity.contains("пассивн")) {
            (true, false) => Some(("Активный", "Пассивный")),
            (false, true) => Some(("Пассивный", "Активный")),
            _ => None,
        };
        if let Some((right, other)) = kind {
            if let Some(answers) = answer_options(right, std::iter::once(other.to_string())) {
                add(Application, name, answers);
            }
        }
    }
    questions
}

fn weighted_question(
    indices: &[usize],
    bank: &[Question],
    topic: &Topic,
    errors: &HashMap<String, u32>,
) -> usize {
    let weight = |i: usize| {
        let id = &topic.els[bank[i].el].id;
        1.0 + 3.0 * f64::from(*errors.get(id).unwrap_or(&0))
    };
    let mut position = random() * indices.iter().map(|&i| weight(i)).sum::<f64>();
    for &i in indices {
        position -= weight(i);
        if position < 0.0 {
            return i;
        }
    }
    indices[0]
}

fn make_round(topic: &Topic, errors: &HashMap<String, u32>) -> Vec<Question> {
    use QuestionKind::*;
    let kinds = [Name, Purpose, Composition, Application];
    let bank = question_bank(topic);
    if bank.is_empty() {
        return Vec::new();
    }
    let mut round = Vec::with_capacity(QUIZ_LENGTH);
    let mut used_elements = HashSet::new();
    let mut used_questions = HashSet::new();
    for n in 0..QUIZ_LENGTH {
        let kind = kinds[n % kinds.len()];
        let groups = [
            (true, true, true),
            (false, true, true),
            (true, false, true),
            (false, false, true),
            (false, false, false),
        ];
        for (same_kind, new_element, new_question) in groups {
            let candidates: Vec<_> = bank
                .iter()
                .enumerate()
                .filter(|(i, q)| {
                    (!same_kind || q.kind == kind)
                        && (!new_element || !used_elements.contains(&q.el))
                        && (!new_question || !used_questions.contains(i))
                })
                .map(|(i, _)| i)
                .collect();
            if !candidates.is_empty() {
                let i = weighted_question(&candidates, &bank, topic, errors);
                let question = &bank[i];
                used_elements.insert(question.el);
                used_questions.insert(i);
                round.push(question.clone());
                break;
            }
        }
    }
    round
}

struct QuizRound {
    questions: Vec<Question>,
    index: usize,
    selected: Option<usize>,
    correct: usize,
}

impl QuizRound {
    fn new(topic: &Topic, errors: &HashMap<String, u32>) -> Self {
        Self {
            questions: make_round(topic, errors),
            index: 0,
            selected: None,
            correct: 0,
        }
    }
}

#[component]
fn Quiz(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    let round = RwSignal::new(QuizRound::new(topic, &ctx.errors.get_untracked()));
    let choose = move |option: usize| {
        let mut result = None;
        round.update(|r| {
            if let Some(question) = r.questions.get(r.index) {
                if r.selected.is_none() && option < question.options.len() {
                    let knew = option == question.right;
                    r.selected = Some(option);
                    r.correct += usize::from(knew);
                    result = Some((question.el, knew));
                }
            }
        });
        if let Some((el, knew)) = result {
            // Тест спрашивает о типе препарата, поэтому верный ответ срок самого термина не продлевает.
            let id = &topic.els[el].id;
            if !knew && ctx.mem.with_untracked(|m| m.cards.contains_key(id)) {
                ctx.mark(id, false);
            } else {
                mark(ctx.errors, id, knew);
            }
        }
    };
    let next = move || {
        round.update(|r| {
            if r.selected.take().is_some() {
                r.index += 1;
            }
        });
    };
    let retry = move || round.set(QuizRound::new(topic, &ctx.errors.get_untracked()));

    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if keys_busy(&ev) {
            return;
        }
        let status = round.with_untracked(|r| {
            r.questions
                .get(r.index)
                .map(|q| (q.options.len(), r.selected.is_some()))
        });
        let Some((option_count, answered)) = status else {
            return;
        };
        let key = ev.key();
        if !answered {
            let number = key.chars().next().and_then(|c| c.to_digit(10)).unwrap_or_default() as usize;
            if key.len() == 1 && (1..=option_count).contains(&number) {
                ev.prevent_default();
                choose(number - 1);
            }
        } else if key == "Enter" || key == " " {
            let on_control = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|e| matches!(e.tag_name().as_str(), "BUTTON" | "A" | "INPUT" | "SUMMARY"));
            if !on_control {
                ev.prevent_default();
                next();
            }
        }
    });
    on_cleanup(move || keys.remove());

    let content = move || {
        round.with(|r| {
            if r.questions.is_empty() {
                return view! {
                    <div class="flash"><p class="pt-text">"Для теста пока нет вопросов."</p></div>
                }.into_any();
            }
            let Some(question) = r.questions.get(r.index) else {
                return view! {
                    <div class="flash quiz-finish">
                        <h2 class="flash-q" tabindex="-1" aria-live="polite">"Тест завершён"</h2>
                        <p class="quiz-total">{format!("{} из {} верно", r.correct, QUIZ_LENGTH)}</p>
                    </div>
                    <div class="flash-actions study-actions">
                        <button class="btn primary" on:click=move |_| retry()>{icon(I_RESET)} "Начать заново"</button>
                    </div>
                }.into_any();
            };
            let selected = r.selected;
            let position = r.index + 1;
            let completed = r.index + usize::from(selected.is_some());
            let progress = format!("transform: scaleX({})", completed as f64 / QUIZ_LENGTH as f64);
            let right = question.right;
            let el = &topic.els[question.el];

            view! {
                <div class="quiz-progress">
                    <p class="flash-kind" aria-live="polite">{format!("Вопрос {position} из {QUIZ_LENGTH}")}</p>
                    <div class="quiz-track" role="progressbar" aria-label="Прогресс теста" aria-valuemin="0" aria-valuemax=QUIZ_LENGTH aria-valuenow=completed>
                        <span style=progress></span>
                    </div>
                </div>
                <div class="flash">
                    <div class="flash-face">
                        <p class="flash-kind">{question.kind.title()}</p>
                        <p class="quiz-context">{question.context.clone()}</p>
                        <h2 class="quiz-question">{question.kind.prompt()}</h2>
                    </div>
                    <div class="opts">
                        {question.options.iter().cloned().enumerate().map(|(index, option)| {
                            let correct = selected.is_some() && index == right;
                            let incorrect = selected == Some(index) && index != right;
                            view! {
                                <button class="opt" class:right=correct class:wrong=incorrect disabled=selected.is_some() on:click=move |_| choose(index)>
                                    <span class="opt-n" aria-hidden="true">{index + 1}</span>
                                    <span>{option}</span>
                                    {correct.then(|| icon(I_CHECK))}
                                    {incorrect.then(|| icon(I_X))}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                    {selected.map(|index| {
                        view! {
                            <p class=if index == right { "result ok" } else { "result no" } aria-live="polite">
                                {if index == right { "Верно" } else { "Неверно" }}
                            </p>
                        }
                    })}
                    {selected.map(|_| {
                        view! {
                            <details class="quiz-explain">
                                <summary>"Разбор препарата" {icon(I_DOWN)}</summary>
                                {char_view(topic, el, 0)}
                            </details>
                        }
                    })}
                </div>
                {selected.map(|_| {
                    view! {
                        <div class="flash-actions study-actions">
                            <button class="btn primary" on:click=move |_| next()>
                                {if position == QUIZ_LENGTH { "Показать результат" } else { "Следующий вопрос" }}
                                {icon(I_NEXT)}
                            </button>
                        </div>
                    }
                })}
                <p class="keys">"1–4 — выбрать ответ · Enter — дальше"</p>
            }.into_any()
        })
    };
    view! { <div class="cards quiz study">{content}</div> }
}

/// Методика по шагам: реактивы и время по порядку.
fn steps_view(el: &'static El) -> Option<AnyView> {
    (!el.steps.is_empty()).then(|| {
        view! {
            <ol class="steps" aria-label="Порядок">
                {el.steps.iter().enumerate().map(|(n, s)| view! { <li><span class="step-n" aria-hidden="true">{n + 1}</span><span>{s.clone()}</span></li> }).collect_view()}
            </ol>
        }
        .into_any()
    })
}

/// Механизм: почему результат именно такой.
fn why_view(el: &'static El) -> Option<AnyView> {
    (!el.why.is_empty()).then(|| view! { <p class="why-so"><b>"Почему так. "</b>{el.why.clone()}</p> }.into_any())
}

/// Методика, снимки термина, его место в дереве и мнемоника группы — под ответом.
fn answer_tail(topic: &'static Topic, tv: &'static TreeView, el: &'static El) -> Option<AnyView> {
    let p = tv.paths.get(&el.id)?;
    Some(
        view! {
            {steps_view(el)}
            {why_view(el)}
            {term_shots(topic, &el.id)}
            {answer_view(topic, el)}
            <p class="flash-path">
                <span class="tag">{format!("{}{}", prefix(&tv.form), p.code)}</span>
                " "
                {p.labels.join(" → ")}
            </p>
            <div class="mnemo flash-mn">
                <p class="mn-h">{icon(I_BULB)} "Как запомнить"</p>
                {(!p.anchor.is_empty()).then(|| {
                    view! {
                        <p class="mn-key">
                            {(!p.cue.is_empty()).then(|| view! { <span class="cue">{p.cue.clone()}</span> " — из " })}
                            <b>{format!("«{}»", p.anchor)}</b>
                        </p>
                    }
                })}
                {(!p.image.is_empty()).then(|| view! { <p class="mn-img">{p.image.clone()}</p> })}
            </div>
        }
        .into_any(),
    )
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
        ctx.mark(&topic.els[i].id, knew);
        if knew { right.update(|n| *n += 1) } else { wrong.update(|n| *n += 1) }
        shown.set(false);
        cur.set(pick(topic, &ctx.errors.get_untracked(), Some(i)));
    };
    // клавиши: пробел — показать ответ, ← / 1 — не знал, → / 2 — знал
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if keys_busy(&ev) {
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
        let question = if rev { el.def.clone() } else { el.display_name(&form).to_string() };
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
            view! {
                <div class="flash-a">
                    {if rev {
                        view! {
                            <p class="flash-term">{el.display_name(&form)}</p>
                            {name_detail(el, &form)}
                            {(!other.is_empty()).then(|| view! { <p class="flash-other">{other.clone()}</p> })}
                        }
                        .into_any()
                    } else {
                        let full = topic.class_of(el).is_some();
                        view! {
                            {name_detail(el, &form)}
                            {(!other.is_empty()).then(|| view! { <p class="flash-other">{other.clone()}</p> })}
                            {(!full && !el.def.is_empty()).then(|| view! { <p class="flash-def">{el.def.clone()}</p> })}
                            {full.then(|| char_view(topic, el, 1))}
                        }
                        .into_any()
                    }}
                    {answer_tail(topic, tv, el)}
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
