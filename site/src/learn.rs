//! «Учить»: одно занятие вместо выбора режима.
//!
//! План занятия составляется сам: сначала термины, которые пора повторить, потом новая группа с её мнемоникой.
//! Чем прочнее термин в памяти, тем труднее задание: развилки и метки → узнать по описанию → вспомнить → написать.
//! После ошибки показывается развилка дерева, которая отличает перепутанные термины, и вопрос возвращается позже.

use crate::memory::{Card, Grade, Memory, FIRM};
use crate::*;
use std::collections::VecDeque;

const MAX_REVIEWS: usize = 16;
/// Через сколько заданий возвращается ошибка.
const RETRY_GAP: usize = 3;
const MAX_RETRIES: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// знакомство с группой: мнемоника, картинка, термины
    Intro,
    /// пройти по развилкам дерева от корня до группы
    Walk,
    /// метка мнемоники → термин
    Cue,
    /// группа → кто из этих терминов в неё входит
    Member,
    /// описание → термин, выбор
    Def,
    /// вспомнить самому и оценить себя
    Recall,
    /// описание → написать название
    Type,
    /// собрать методику: шаги по порядку
    Steps,
    /// назвать всю группу
    Group,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub kind: Kind,
    pub leaf: usize,
    pub els: Vec<usize>,
    pub retry: u8,
}

/// Конечная группа дерева; термины — в порядке мнемоники.
#[derive(Clone)]
pub struct Leaf {
    code: String,
    path: Vec<String>,
    node: &'static Node,
    els: Vec<usize>,
}

pub fn leaves(topic: &'static Topic, form: usize) -> Vec<Leaf> {
    fn go(topic: &'static Topic, n: &'static Node, code: String, path: Vec<String>, out: &mut Vec<Leaf>) {
        if n.children.is_empty() {
            let els = mnemonic_order(n).iter().filter_map(|id| topic.idx.get(id).copied()).collect();
            out.push(Leaf { code, path, node: n, els });
            return;
        }
        for (i, c) in n.children.iter().enumerate() {
            let mut p = path.clone();
            p.push(c.label.clone().unwrap_or_default());
            go(topic, c, child_code(&code, i), p, out);
        }
    }
    let mut out = Vec::new();
    go(topic, &topic.trees[form].tree.root, String::new(), Vec::new(), &mut out);
    out
}

// ---------- какие задания подходят термину ----------

/// Название выдаёт себя в описании («бруцеллёзная вакцина» — «профилактика бруцеллёза»): угадывать нечего.
fn leaks(name: &str, def: &str) -> bool {
    let norm = |s: &str| s.to_lowercase().replace('ё', "е");
    let def = norm(def);
    norm(name)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 5)
        .any(|w| def.contains(&w.chars().take(5).collect::<String>()))
}

fn def_works(topic: &Topic, form: &str, i: usize) -> bool {
    let el = &topic.els[i];
    !el.def.is_empty()
        && !leaks(el.display_name(form), &el.def)
        && !topic.els.iter().enumerate().any(|(j, o)| j != i && o.def == el.def)
}

/// Методику из двух шагов собирать незачем: порядок в ней очевиден.
fn steps_work(el: &El) -> bool {
    el.steps.len() >= 3
}

fn cue_of(tv: &TreeView, el: &El) -> String {
    tv.paths.get(&el.id).map(|p| p.cue.clone()).unwrap_or_default()
}

fn cue_works(topic: &Topic, tv: &TreeView, leaf: &Leaf, i: usize) -> bool {
    let cue = cue_of(tv, &topic.els[i]);
    let name = topic.els[i].display_name(&tv.form).to_lowercase();
    !cue.is_empty()
        && !name.contains(&cue.to_lowercase())
        && leaf.els.iter().filter(|&&j| cue_of(tv, &topic.els[j]) == cue).count() == 1
}

fn pick_kind(topic: &Topic, tv: &TreeView, leaf: &Leaf, i: usize, card: Option<&Card>) -> Kind {
    let def = def_works(topic, &tv.form, i);
    let (s, reps) = card.map_or((0.0, 0), |c| (c.s, c.reps));
    let odd = reps % 2 == 1;
    if steps_work(&topic.els[i]) && reps % 3 == 2 {
        return Kind::Steps;
    }
    if s < FIRM {
        // первые шаги: дерево и мнемоника
        match rnd(3) {
            0 if cue_works(topic, tv, leaf, i) => Kind::Cue,
            1 => Kind::Member,
            _ => Kind::Walk,
        }
    } else if s < 12.0 {
        match (def, odd) {
            (true, true) => Kind::Def,
            (false, false) => Kind::Walk,
            _ => Kind::Recall,
        }
    } else if def && odd {
        Kind::Type
    } else if reps % 4 == 0 {
        Kind::Walk
    } else {
        Kind::Recall
    }
}

/// Первые вопросы о новой группе. Дорога по дереву у всей группы одна, поэтому проходим её один раз,
/// а дальше чередуем задания, которые различают сами термины.
fn first_kind(topic: &Topic, tv: &TreeView, leaf: &Leaf, i: usize, n: usize) -> Kind {
    if n == 0 {
        return Kind::Walk;
    }
    let mut fit = vec![Kind::Member];
    if cue_works(topic, tv, leaf, i) {
        fit.insert(0, Kind::Cue);
    }
    if def_works(topic, &tv.form, i) {
        fit.push(Kind::Def);
    }
    fit[(n - 1) % fit.len()]
}

fn easier(topic: &Topic, tv: &TreeView, leaf: &Leaf, i: usize, failed: Kind) -> Kind {
    match failed {
        Kind::Walk | Kind::Steps => failed,
        Kind::Cue => Kind::Member,
        _ if cue_works(topic, tv, leaf, i) => Kind::Cue,
        _ => Kind::Member,
    }
}

/// Насколько близко термины стоят в дереве: число общих развилок.
fn closeness(a: &str, b: &str) -> usize {
    a.split('.').zip(b.split('.')).take_while(|(x, y)| x == y).count()
}

/// Варианты ответа: сначала те, с кем этот термин уже путали, потом соседи по дереву.
/// В вопросе «кто из этой группы» остальные варианты — из других групп.
fn choices(topic: &Topic, tv: &TreeView, mem: &Memory, i: usize, kind: Kind) -> (Vec<usize>, usize) {
    let el = &topic.els[i];
    let code = |e: &El| tv.paths.get(&e.id).map(|p| p.code.clone()).unwrap_or_default();
    let own = code(el);
    let mut others: Vec<usize> = (0..topic.els.len())
        .filter(|&j| j != i && topic.els[j].def != el.def && topic.els[j].display_name(&tv.form) != el.display_name(&tv.form))
        .filter(|&j| kind != Kind::Member || code(&topic.els[j]) != own)
        .collect();
    shuffle(&mut others);
    others.sort_by_key(|&j| {
        let o = &topic.els[j];
        std::cmp::Reverse((mem.mixed(&el.id, &o.id), closeness(&own, &code(o))))
    });
    others.truncate(3);
    others.push(i);
    shuffle(&mut others);
    let right = others.iter().position(|&j| j == i).unwrap_or(0);
    (others, right)
}

// ---------- план занятия ----------

pub fn due_today(topic: &Topic, mem: &Memory) -> usize {
    let day = memory::today();
    topic.els.iter().filter(|e| mem.is_due(&e.id, day)).count()
}

pub fn new_left(topic: &Topic, mem: &Memory) -> usize {
    topic.els.iter().filter(|e| !mem.cards.contains_key(&e.id)).count()
}

/// Сколько терминов держится в памяти сейчас (сумма вероятностей вспомнить).
pub fn remembered(topic: &Topic, mem: &Memory) -> usize {
    let day = memory::today();
    topic.els.iter().map(|e| mem.held(&e.id, day)).sum::<f64>().round() as usize
}

fn review_steps(topic: &Topic, tv: &TreeView, lv: &[Leaf], mem: &Memory, ids: &[usize]) -> Vec<Step> {
    let mut steps = Vec::new();
    for (l, leaf) in lv.iter().enumerate() {
        let here: Vec<usize> = leaf.els.iter().copied().filter(|i| ids.contains(i)).collect();
        // Пора повторить почти всю группу, и она уже не новая: назвать её целиком быстрее, чем по одному.
        let firm = here.iter().all(|&i| mem.cards.get(&topic.els[i].id).is_some_and(|c| c.s >= FIRM));
        if here.len() >= 3 && firm {
            // Назвать группу мало: у двух методов из неё ещё и собрать порядок шагов.
            let mut methods: Vec<usize> = here.iter().copied().filter(|&i| steps_work(&topic.els[i])).collect();
            shuffle(&mut methods);
            steps.extend(methods.into_iter().take(2).map(|i| Step { kind: Kind::Steps, leaf: l, els: vec![i], retry: 0 }));
            steps.push(Step { kind: Kind::Group, leaf: l, els: here, retry: 0 });
        } else {
            steps.extend(here.into_iter().map(|i| {
                let kind = pick_kind(topic, tv, leaf, i, mem.cards.get(&topic.els[i].id));
                Step { kind, leaf: l, els: vec![i], retry: 0 }
            }));
        }
    }
    shuffle(&mut steps);
    steps
}

/// План на сейчас: повторения вперемешку с новыми группами. Много повторений — новых групп нет.
pub fn plan(topic: &'static Topic, form: usize, mem: &Memory, day: i64) -> Vec<Step> {
    let tv = &topic.trees[form];
    let lv = leaves(topic, form);
    let mut due: Vec<usize> = (0..topic.els.len()).filter(|&i| mem.is_due(&topic.els[i].id, day)).collect();
    due.sort_by(|&a, &b| mem.recall(&topic.els[a].id, day).total_cmp(&mem.recall(&topic.els[b].id, day)));
    due.truncate(MAX_REVIEWS);
    let new_groups = match due.len() {
        // у методик вдвое больше заданий: к каждому термину ещё порядок шагов
        0 if topic.els.iter().any(steps_work) => 1,
        0 => 2,
        1..=9 => 1,
        _ => 0,
    };
    let mut reviews = review_steps(topic, tv, &lv, mem, &due).into_iter();
    let fresh = |leaf: &Leaf| -> Vec<usize> { leaf.els.iter().copied().filter(|&i| !mem.cards.contains_key(&topic.els[i].id)).collect() };

    let mut out: Vec<Step> = reviews.by_ref().take(2).collect();
    let mut finals = Vec::new();
    for (l, leaf) in lv.iter().enumerate().filter(|(_, leaf)| !fresh(leaf).is_empty()).take(new_groups) {
        out.push(Step { kind: Kind::Intro, leaf: l, els: leaf.els.clone(), retry: 0 });
        let mut terms = fresh(leaf);
        shuffle(&mut terms);
        for (n, &i) in terms.iter().enumerate() {
            out.push(Step { kind: first_kind(topic, tv, leaf, i, n), leaf: l, els: vec![i], retry: 0 });
            if n % 2 == 1 {
                out.extend(reviews.next());
            }
        }
        out.extend(terms.iter().filter(|&&i| steps_work(&topic.els[i])).map(|&i| Step { kind: Kind::Steps, leaf: l, els: vec![i], retry: 0 }));
        // Вся группа — ближе к концу, когда мнемоника уже успела остыть.
        finals.push(Step { kind: Kind::Group, leaf: l, els: leaf.els.clone(), retry: 0 });
    }
    out.extend(reviews);
    out.extend(finals);
    out
}

/// Повторить раньше срока: десять терминов, которые держатся слабее всего.
fn plan_ahead(topic: &'static Topic, form: usize, mem: &Memory, day: i64) -> Vec<Step> {
    let mut ids: Vec<usize> = (0..topic.els.len()).filter(|&i| mem.cards.contains_key(&topic.els[i].id)).collect();
    ids.sort_by(|&a, &b| mem.recall(&topic.els[a].id, day).total_cmp(&mem.recall(&topic.els[b].id, day)));
    ids.truncate(10);
    review_steps(topic, &topic.trees[form], &leaves(topic, form), mem, &ids)
}

// ---------- развилки ----------

#[derive(Clone)]
struct Fork {
    question: String,
    options: Vec<String>,
    right: usize,
}

fn fork_at(node: &Node, right: usize) -> Fork {
    Fork {
        question: rule_text(node).unwrap_or_else(|| "В какую группу он попадает?".into()),
        options: node.children.iter().map(|c| c.label.clone().unwrap_or_default()).collect(),
        right,
    }
}

fn forks(root: &'static Node, code: &str) -> Vec<Fork> {
    let mut node = root;
    let mut out = Vec::new();
    for part in code.split('.').filter_map(|p| p.parse::<usize>().ok()) {
        out.push(fork_at(node, part - 1));
        node = &node.children[part - 1];
    }
    out
}

/// Чем отличаются два термина: вопрос первой развилки, где они расходятся, и ответ каждого.
#[derive(Debug, PartialEq)]
struct Contrast {
    question: String,
    a: String,
    b: String,
}

fn contrast(topic: &'static Topic, tv: &'static TreeView, a: usize, b: usize) -> Option<Contrast> {
    let (ea, eb) = (&topic.els[a], &topic.els[b]);
    let (pa, pb) = (tv.paths.get(&ea.id)?, tv.paths.get(&eb.id)?);
    let same = closeness(&pa.code, &pb.code);
    let (fa, fb) = (forks(&tv.tree.root, &pa.code), forks(&tv.tree.root, &pb.code));
    if let (Some(x), Some(y)) = (fa.get(same), fb.get(same)) {
        return Some(Contrast { question: x.question.clone(), a: x.options[x.right].clone(), b: y.options[y.right].clone() });
    }
    let group = pa.labels.last().cloned().unwrap_or_default();
    // Одна группа: различает метка мнемоники, а если и она общая — описание.
    let (x, y) = if pa.cue != pb.cue { (pa.cue.clone(), pb.cue.clone()) } else { (ea.def.clone(), eb.def.clone()) };
    (x != y).then(|| Contrast { question: format!("Одна группа: {group}. Различайте так:"), a: x, b: y })
}

// ---------- проверка написанного ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Typed {
    Exact,
    Typo,
    Wrong(Option<usize>),
}

fn norm(s: &str) -> String {
    let s: String = s.to_lowercase().replace('ё', "е").chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (diag + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Принимаются полное название и сокращение рода («B. anthracis»); одна-две описки не ошибка, но отмечаются.
fn check_typed(topic: &Topic, form: &str, i: usize, text: &str) -> Typed {
    let text = norm(text);
    let forms = |j: usize| -> Vec<String> {
        let full = norm(topic.els[j].display_name(form));
        let short = full.split_once(' ').and_then(|(genus, rest)| genus.chars().next().map(|c| format!("{c} {rest}")));
        std::iter::once(full).chain(short).collect()
    };
    if text.is_empty() {
        return Typed::Wrong(None);
    }
    if forms(i).contains(&text) {
        return Typed::Exact;
    }
    let near = |j: usize| forms(j).iter().map(|f| distance(f, &text)).min().unwrap_or(usize::MAX);
    let other = (0..topic.els.len()).filter(|&j| j != i).min_by_key(|&j| near(j));
    let (d, o) = (near(i), other.map_or(usize::MAX, near));
    let limit = (text.chars().count() / 7).clamp(1, 3);
    if d <= limit && d < o {
        Typed::Typo
    } else {
        Typed::Wrong(other.filter(|_| o <= limit))
    }
}

// ---------- занятие ----------

type Done = Callback<Vec<(usize, Grade)>>;

#[derive(Clone, Default)]
struct Stats {
    done: usize,
    total: usize,
    /// термины, вспомненные с первого раза, и те, что вернутся завтра
    ok: Vec<usize>,
    failed: Vec<usize>,
    fresh: usize,
}

fn days_word(n: i64) -> String {
    match n {
        1 => "завтра".into(),
        _ => format!("через {}", plural(n as usize, "день", "дня", "дней")),
    }
}

/// Клавиши занятия нажимают кнопки с пометкой data-k: цифры — варианты, Enter и пробел — главная кнопка.
fn press_keys(ev: &web_sys::KeyboardEvent) {
    if crate::keys_busy(ev) {
        return;
    }
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let tag = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).map(|e| e.tag_name()).unwrap_or_default();
    let key = ev.key();
    let k = match key.as_str() {
        "Enter" | " " if matches!(tag.as_str(), "BUTTON" | "A" | "SUMMARY") => return,
        " " if tag == "INPUT" => return,
        "Enter" | " " => "go",
        d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && tag != "INPUT" => d,
        _ => return,
    };
    let button = doc.query_selector(&format!(".learn [data-k=\"{k}\"]:not(:disabled)")).ok().flatten();
    if let Some(b) = button.and_then(|b| b.dyn_into::<web_sys::HtmlElement>().ok()) {
        ev.prevent_default();
        b.click();
    }
}

#[component]
pub fn Learn(ctx: Ctx) -> impl IntoView {
    let topic = ctx.topic;
    let form = ctx.form.get_untracked();
    let tv = &topic.trees[form];
    let lv = StoredValue::new(leaves(topic, form));
    let day = memory::today();

    let queue = StoredValue::new(VecDeque::<Step>::new());
    let cur = RwSignal::new(None::<Step>);
    let stats = RwSignal::new(Stats::default());
    // карточка улетает по дуге: вспомнили — вправо вверх, нет — обратно влево вниз
    let leaving = RwSignal::new(None::<bool>);

    let start = move |steps: Vec<Step>| {
        let mut q: VecDeque<Step> = steps.into();
        stats.set(Stats { total: q.len(), ..Stats::default() });
        cur.set(q.pop_front());
        queue.set_value(q);
    };
    start(ctx.mem.with_untracked(|m| plan(topic, form, m, day)));

    let done: Done = Callback::new(move |grades: Vec<(usize, Grade)>| {
        if leaving.get_untracked().is_some() {
            return;
        }
        let Some(step) = cur.get_untracked() else { return };
        let mut again = Vec::new();
        for &(i, g) in &grades {
            let id = &topic.els[i].id;
            let first_time = stats.with_untracked(|s| !s.ok.contains(&i) && !s.failed.contains(&i));
            stats.update(|s| {
                if first_time && ctx.mem.with_untracked(|m| !m.cards.contains_key(id)) {
                    s.fresh += 1;
                }
                if g == Grade::Again {
                    s.ok.retain(|x| *x != i);
                    if !s.failed.contains(&i) {
                        s.failed.push(i);
                    }
                } else if first_time {
                    s.ok.push(i);
                }
            });
            ctx.grade(id, g);
            if g == Grade::Again && step.retry < MAX_RETRIES {
                again.push(i);
            }
        }
        queue.update_value(|q| {
            for (n, i) in again.iter().enumerate() {
                let kind = lv.with_value(|lv| easier(topic, tv, &lv[step.leaf], *i, step.kind));
                let at = (RETRY_GAP + n).min(q.len());
                q.insert(at, Step { kind, leaf: step.leaf, els: vec![*i], retry: step.retry + 1 });
            }
        });
        stats.update(|s| {
            s.done += 1;
            s.total += again.len();
        });
        leaving.set(Some(grades.iter().all(|(_, g)| *g != Grade::Again)));
        set_timeout(
            move || {
                if leaving.try_set(None).is_some() {
                    return; // экран уже закрыт
                }
                let next = queue.try_update_value(|q| q.pop_front()).flatten();
                cur.set(next);
                if let Some(w) = web_sys::window() {
                    w.scroll_to_with_x_and_y(0.0, 0.0);
                }
                focus_on(".learn .flash-q");
            },
            std::time::Duration::from_millis(if reduced_motion() { 0 } else { 170 }),
        );
    });

    let keys = window_event_listener(leptos::ev::keydown, move |ev| press_keys(&ev));
    on_cleanup(move || keys.remove());

    let body = move || match cur.get() {
        None => finish_view(ctx, form, stats, Callback::new(start)),
        Some(step) => {
            let leaf = lv.with_value(|lv| lv[step.leaf].clone());
            let why = why_text(ctx, &step, day);
            let inner = match step.kind {
                Kind::Intro => intro_view(ctx, tv, leaf, done),
                Kind::Walk => walk_view(ctx, tv, leaf, step.els[0], done),
                Kind::Cue | Kind::Def | Kind::Member => choice_view(ctx, tv, leaf, step.els[0], step.kind, done),
                Kind::Recall => recall_view(ctx, tv, step.els[0], done),
                Kind::Type => type_view(ctx, tv, step.els[0], done),
                Kind::Steps => steps_task(ctx, tv, step.els[0], done),
                Kind::Group => group_view(ctx, tv, leaf, step.els.clone(), done),
            };
            view! {
                <div class="arc" class:leave-ok=move || leaving.get() == Some(true) class:leave-no=move || leaving.get() == Some(false)>
                    <div class="arc-in">
                        <p class="why">{why}</p>
                        {inner}
                    </div>
                </div>
            }
            .into_any()
        }
    };

    view! {
        <div class="cards study learn">
            <h1 class="sr">{format!("{} — занятие", topic.title)}</h1>
            {move || {
                cur.with(|c| c.is_some()).then(|| {
                    let frac = move || stats.with(|s| s.done as f64 / s.total.max(1) as f64);
                    view! {
                        <div class="quiz-track" role="progressbar" aria-label="Пройдено" aria-valuemin="0" aria-valuemax=move || stats.with(|s| s.total) aria-valuenow=move || stats.with(|s| s.done)>
                            <span style=move || format!("transform: scaleX({:.4})", frac())></span>
                        </div>
                    }
                })
            }}
            {body}
        </div>
    }
}

fn why_text(ctx: Ctx, step: &Step, day: i64) -> String {
    let n = step.els.len();
    match step.kind {
        Kind::Intro => return format!("Новая группа · {}", plural(n, "термин", "термина", "терминов")),
        Kind::Group => return "Вся группа сразу".into(),
        _ if step.retry > 0 => return "Ещё раз то, что не вышло".into(),
        _ => {}
    }
    let id = &ctx.topic.els[step.els[0]].id;
    ctx.mem.with_untracked(|m| match m.cards.get(id) {
        None => "Новый термин".into(),
        Some(c) if c.last >= day => "Закрепляем сегодняшнее".into(),
        Some(c) => format!("Повторение · {} назад", plural((day - c.last) as usize, "день", "дня", "дней")),
    })
}

fn go_button(text: &'static str, act: impl Fn() + 'static) -> AnyView {
    view! {
        <div class="flash-actions study-actions">
            <button class="btn primary" data-k="go" on:click=move |_| act()>{text} {icon(I_NEXT)}</button>
        </div>
    }
    .into_any()
}

fn verdict(ok: bool, text: &str) -> AnyView {
    view! { <p class=if ok { "result ok" } else { "result no" } aria-live="polite">{text.to_string()}</p> }.into_any()
}

/// «Чем отличаются»: развилка, на которой расходятся правильный и выбранный термины.
fn contrast_view(topic: &'static Topic, tv: &'static TreeView, a: usize, b: usize) -> Option<AnyView> {
    let c = contrast(topic, tv, a, b)?;
    let name = |i: usize| topic.els[i].display_name(&tv.form).to_string();
    Some(
        view! {
            <div class="contrast">
                <p class="contrast-h">"Чем отличаются"</p>
                <p class="contrast-q">{c.question}</p>
                <dl>
                    <div class="yes"><dt>{name(a)}</dt><dd>{c.a}</dd></div>
                    <div class="nope"><dt>{name(b)}</dt><dd>{c.b}</dd></div>
                </dl>
            </div>
        }
        .into_any(),
    )
}

/// Всё о термине после ответа: перевод, описание, мнемоника.
fn facts(topic: &'static Topic, tv: &'static TreeView, i: usize) -> AnyView {
    let el = &topic.els[i];
    let other = el.other(&tv.form).to_string();
    let full = topic.class_of(el).is_some();
    view! {
        <div class="flash-a">
            {name_detail(el, &tv.form)}
            {(!other.is_empty()).then(|| view! { <p class="flash-other">{other}</p> })}
            {(!full && !el.def.is_empty()).then(|| view! { <p class="flash-def">{el.def.clone()}</p> })}
            {full.then(|| char_view(topic, el, 1))}
            {answer_tail(topic, tv, el)}
        </div>
    }
    .into_any()
}

fn face(kind: &'static str, question: String) -> AnyView {
    view! {
        <div class="flash-face">
            <p class="flash-kind">{kind}</p>
            <h2 class="flash-q" tabindex="-1">{question}</h2>
        </div>
    }
    .into_any()
}

fn trail(path: &[String]) -> AnyView {
    view! { <ol class="trail">{path.iter().map(|p| view! { <li>{p.clone()}</li> }).collect_view()}</ol> }.into_any()
}

fn intro_view(ctx: Ctx, tv: &'static TreeView, leaf: Leaf, done: Done) -> AnyView {
    let topic = ctx.topic;
    let node = leaf.node;
    let cls = node.cls.as_ref().and_then(|k| topic.classes.get(k));
    let title = leaf.path.last().cloned().unwrap_or_else(|| "Все термины".into());
    let terms = leaf
        .els
        .iter()
        .map(|&i| {
            let el = &topic.els[i];
            let cue = cue_of(tv, el);
            let other = el.other(&tv.form).to_string();
            view! {
                <li>
                    <div>
                        {(!cue.is_empty()).then(|| view! { <span class="cue">{cue}</span> })}
                        <b>{el.display_name(&tv.form).to_string()}</b>
                        {(!other.is_empty()).then(|| view! { <span class="tother">{other}</span> })}
                        {(!el.def.is_empty()).then(|| view! { <span class="intro-def">{el.def.clone()}</span> })}
                        {steps_view(el)}
                        {term_shots(topic, &el.id)}
                    </div>
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="flash">
            <div class="flash-face">
                {trail(&leaf.path[..leaf.path.len().saturating_sub(1)])}
                <h2 class="flash-q" tabindex="-1">{title}</h2>
            </div>
            {(node.anchor.is_some() || node.image.is_some()).then(|| view! {
                <div class="mnemo flash-mn">
                    <p class="mn-h">{icon(I_BULB)} "Как запомнить"</p>
                    {node.anchor.clone().map(|a| view! { <p class="mn-key"><b>{a}</b></p> })}
                    {node.image.clone().map(|t| view! { <p class="mn-img">{t}</p> })}
                </div>
            })}
            <ul class="intro cascade">{terms}</ul>
            {cls.map(class_card)}
        </div>
        {go_button("Запомнил, проверить", move || done.run(Vec::new()))}
    }
    .into_any()
}

fn walk_view(ctx: Ctx, tv: &'static TreeView, leaf: Leaf, i: usize, done: Done) -> AnyView {
    let topic = ctx.topic;
    let el = &topic.els[i];
    let steps = StoredValue::new(forks(&tv.tree.root, &leaf.code));
    let len = steps.with_value(|s| s.len());
    let at = RwSignal::new(0usize);
    let wrong = RwSignal::new(None::<usize>);
    let slips = RwSignal::new(0u32);
    let path = leaf.path.clone();
    let choose = move |n: usize| {
        if wrong.get_untracked().is_some() {
            return;
        }
        let right = steps.with_value(|s| s.get(at.get_untracked()).map(|f| f.right));
        if right == Some(n) {
            at.update(|a| *a += 1);
        } else {
            slips.update(|s| *s += 1);
            wrong.set(Some(n));
        }
    };
    let body = move || {
        let a = at.get();
        if a >= len {
            let clean = slips.get_untracked() == 0;
            return view! {
                {verdict(clean, if clean { "Дорога верная" } else { "Дошли, но с ошибкой: термин вернётся" })}
                <div class="flash-a">{answer_tail(topic, tv, el)}</div>
                {go_button("Дальше", move || done.run(vec![(i, if slips.get_untracked() == 0 { Grade::Good } else { Grade::Again })]))}
            }
            .into_any();
        }
        let f = steps.with_value(|s| s[a].clone());
        let picked = wrong.get();
        let right = f.right;
        let answer = f.options[right].clone();
        view! {
            <div class="fork">
                <p class="fork-q">{f.question}</p>
                <div class="opts cascade">
                    {f.options.into_iter().enumerate().map(|(n, o)| view! {
                        <button class="opt" data-k=(n + 1).to_string() class:right=picked.is_some() && n == right class:wrong=picked == Some(n) disabled=picked.is_some() on:click=move |_| choose(n)>
                            <span class="opt-n" aria-hidden="true">{n + 1}</span>
                            <span>{o}</span>
                            {(picked.is_some() && n == right).then(|| icon(I_CHECK))}
                            {(picked == Some(n)).then(|| icon(I_X))}
                        </button>
                    }).collect_view()}
                </div>
                {picked.map(|_| view! {
                    {verdict(false, &format!("Нет, здесь — «{answer}»"))}
                    {go_button("Понятно, дальше", move || { wrong.set(None); at.update(|a| *a += 1); })}
                })}
            </div>
        }
        .into_any()
    };
    let other = el.other(&tv.form).to_string();
    view! {
        <div class="flash">
            {face("Проведите термин по дереву", el.display_name(&tv.form).to_string())}
            {(!other.is_empty()).then(|| view! { <p class="flash-other tight">{other}</p> })}
            {move || trail(&path[..at.get().min(path.len())])}
            {body}
        </div>
    }
    .into_any()
}

fn choice_view(ctx: Ctx, tv: &'static TreeView, leaf: Leaf, i: usize, kind: Kind, done: Done) -> AnyView {
    let topic = ctx.topic;
    let el = &topic.els[i];
    let (options, right) = ctx.mem.with_untracked(|m| choices(topic, tv, m, i, kind));
    let picked = RwSignal::new(None::<usize>);
    let opts = StoredValue::new(options.clone());
    let choose = move |n: usize| {
        if picked.get_untracked().is_none() {
            picked.set(Some(n));
            if n != right {
                ctx.mem.update(|m| m.mix(&el.id, &topic.els[opts.with_value(|o| o[n])].id));
            }
        }
    };
    let head = if kind == Kind::Cue {
        view! {
            <div class="flash-face">
                <p class="flash-kind">"Кто прячется за меткой?"</p>
                <h2 class="flash-q cue-q" tabindex="-1">{format!("«{}»", cue_of(tv, el))}</h2>
                {trail(&leaf.path)}
            </div>
        }
        .into_any()
    } else if kind == Kind::Member {
        view! {
            <div class="flash-face">
                <p class="flash-kind">"Кто из этой группы?"</p>
                <h2 class="flash-q" tabindex="-1">{leaf.path.last().cloned().unwrap_or_default()}</h2>
                {trail(&leaf.path[..leaf.path.len().saturating_sub(1)])}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="flash-face">
                <p class="flash-kind">"Какой это термин?"</p>
                <h2 class="flash-q small" tabindex="-1">{el.def.clone()}</h2>
            </div>
        }
        .into_any()
    };
    let buttons = options
        .into_iter()
        .enumerate()
        .map(|(n, j)| {
            view! {
                <button
                    class="opt"
                    data-k=(n + 1).to_string()
                    class:right=move || picked.get().is_some() && n == right
                    class:wrong=move || picked.get() == Some(n) && n != right
                    disabled=move || picked.get().is_some()
                    on:click=move |_| choose(n)
                >
                    <span class="opt-n" aria-hidden="true">{n + 1}</span>
                    <span>{topic.els[j].display_name(&tv.form).to_string()}</span>
                    {move || (picked.get().is_some() && n == right).then(|| icon(I_CHECK))}
                    {move || (picked.get() == Some(n) && n != right).then(|| icon(I_X))}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="flash">
            {head}
            <div class="opts cascade">{buttons}</div>
            {move || picked.get().map(|n| {
                let ok = n == right;
                view! {
                    {verdict(ok, if ok { "Верно" } else { "Нет" })}
                    {(!ok).then(|| contrast_view(topic, tv, i, opts.with_value(|o| o[n]))).flatten()}
                    {facts(topic, tv, i)}
                    {go_button("Дальше", move || done.run(vec![(i, if ok { Grade::Good } else { Grade::Again })]))}
                }
            })}
        </div>
    }
    .into_any()
}

/// Самооценка: три кнопки, от неё зависит срок следующего повторения.
fn self_grade(i: usize, done: Done) -> AnyView {
    let b = move |g: Grade| move |_| done.run(vec![(i, g)]);
    view! {
        <div class="flash-actions grades">
            <button class="btn no" data-k="1" on:click=b(Grade::Again)>"Забыл"</button>
            <button class="btn hard" data-k="2" on:click=b(Grade::Hard)>"С трудом"</button>
            <button class="btn ok" data-k="3" on:click=b(Grade::Good)>"Вспомнил"</button>
        </div>
    }
    .into_any()
}

fn recall_view(ctx: Ctx, tv: &'static TreeView, i: usize, done: Done) -> AnyView {
    let topic = ctx.topic;
    let shown = RwSignal::new(false);
    view! {
        <div class="flash">
            {face("Вспомните: что это и в какой группе?", topic.els[i].display_name(&tv.form).to_string())}
            {move || shown.get().then(|| facts(topic, tv, i))}
            {move || if shown.get() { self_grade(i, done) } else { go_button("Показать ответ", move || shown.set(true)) }}
        </div>
    }
    .into_any()
}

fn type_view(ctx: Ctx, tv: &'static TreeView, i: usize, done: Done) -> AnyView {
    let topic = ctx.topic;
    let el = &topic.els[i];
    let text = RwSignal::new(String::new());
    let result = RwSignal::new(None::<Typed>);
    let check = move || {
        if result.get_untracked().is_some() {
            return;
        }
        let r = text.with_untracked(|t| check_typed(topic, &tv.form, i, t));
        if let Typed::Wrong(Some(j)) = r {
            ctx.mem.update(|m| m.mix(&el.id, &topic.els[j].id));
        }
        result.set(Some(r));
    };
    view! {
        <div class="flash">
            <div class="flash-face">
                <p class="flash-kind">"Напишите название"</p>
                <h2 class="flash-q small" tabindex="-1">{el.def.clone()}</h2>
            </div>
            <input
                class="type"
                type="text"
                aria-label="Название термина"
                placeholder=if tv.form == "lat" { "по-латыни, можно «B. anthracis»" } else { "название" }
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                readonly=move || result.get().is_some()
                on:input=move |ev| text.set(event_target_value(&ev))
            />
            {move || match result.get() {
                None => view! {
                    <div class="flash-actions">
                        <button class="btn" on:click=move |_| result.set(Some(Typed::Wrong(None)))>"Не помню"</button>
                        <button class="btn primary" data-k="go" disabled=move || text.with(|t| t.trim().is_empty()) on:click=move |_| check()>"Проверить"</button>
                    </div>
                }.into_any(),
                Some(r) => {
                    let name = el.display_name(&tv.form);
                    let (ok, msg, grade) = match r {
                        Typed::Exact => (true, "Верно".to_string(), Grade::Good),
                        Typed::Typo => (true, format!("Верно, но с опиской. Правильно: {name}"), Grade::Hard),
                        Typed::Wrong(_) => (false, format!("Правильно: {name}"), Grade::Again),
                    };
                    view! {
                        {verdict(ok, &msg)}
                        {if let Typed::Wrong(Some(j)) = r { contrast_view(topic, tv, i, j) } else { None }}
                        {facts(topic, tv, i)}
                        {go_button("Дальше", move || done.run(vec![(i, grade)]))}
                    }.into_any()
                }
            }}
        </div>
    }
    .into_any()
}

/// «Соберите методику»: шаги перемешаны, нажимать нужно по порядку. Ошибочный шаг краснеет, пока не найден верный.
fn steps_task(ctx: Ctx, tv: &'static TreeView, i: usize, done: Done) -> AnyView {
    let topic = ctx.topic;
    let el = &topic.els[i];
    let len = el.steps.len();
    let mut mixed: Vec<usize> = (0..len).collect();
    while mixed.windows(2).all(|w| w[0] < w[1]) {
        shuffle(&mut mixed);
    }
    let placed = RwSignal::new(0usize);
    let wrong = RwSignal::new(None::<usize>);
    let slips = RwSignal::new(0u32);
    let choose = move |s: usize| {
        if s < placed.get_untracked() {
            return;
        }
        if s == placed.get_untracked() {
            placed.update(|p| *p += 1);
            wrong.set(None);
        } else if wrong.get_untracked() != Some(s) {
            slips.update(|n| *n += 1);
            wrong.set(Some(s));
        }
    };
    let buttons = mixed
        .into_iter()
        .map(|s| {
            view! {
                <button
                    class="opt"
                    class:right=move || s < placed.get()
                    class:wrong=move || wrong.get() == Some(s)
                    disabled=move || s < placed.get()
                    on:click=move |_| choose(s)
                >
                    <span class="opt-n">{move || if s < placed.get() { (s + 1).to_string() } else { "·".into() }}</span>
                    <span>{el.steps[s].clone()}</span>
                    {move || (wrong.get() == Some(s)).then(|| icon(I_X))}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="flash">
            {face("Нажимайте шаги по порядку", el.display_name(&tv.form).to_string())}
            <p class="flash-other tight" aria-live="polite">
                {move || if wrong.get().is_some() { "Не этот. Что делают раньше?".to_string() } else if placed.get() < len { format!("Шаг {} из {len}", placed.get() + 1) } else { "Методика собрана".into() }}
            </p>
            // собранная методика ниже показана по порядку, перемешанный список больше не нужен
            <div class="opts cascade" style=move || if placed.get() == len { "display: none" } else { "" }>{buttons}</div>
            {move || (placed.get() == len).then(|| {
                let (ok, msg, grade) = match slips.get_untracked() {
                    0 => (true, "Верно, без ошибок", Grade::Good),
                    1 => (true, "Верно, но с одной ошибкой", Grade::Hard),
                    _ => (false, "Порядок пока путается: термин вернётся", Grade::Again),
                };
                view! {
                    {verdict(ok, msg)}
                    {facts(topic, tv, i)}
                    {go_button("Дальше", move || done.run(vec![(i, grade)]))}
                }
            })}
        </div>
    }
    .into_any()
}

fn group_view(ctx: Ctx, tv: &'static TreeView, leaf: Leaf, els: Vec<usize>, done: Done) -> AnyView {
    let topic = ctx.topic;
    let shown = RwSignal::new(false);
    let missed = RwSignal::new(HashSet::<usize>::new());
    let all = StoredValue::new(els.clone());
    let n = els.len();
    let whole = n == leaf.els.len();
    let title = leaf.path.last().cloned().unwrap_or_default();
    let slots = els
        .into_iter()
        .map(|i| {
            let el = &topic.els[i];
            let cue = cue_of(tv, el);
            let toggle = move |_| {
                missed.update(|m| {
                    if !m.remove(&i) {
                        m.insert(i);
                    }
                })
            };
            view! {
                <li>
                    <button class="slot" class:open=move || shown.get() class:missed=move || missed.with(|m| m.contains(&i))
                        disabled=move || !shown.get() aria-pressed=move || missed.with(|m| m.contains(&i)).to_string() on:click=toggle>
                        <span class="cue">{if cue.is_empty() { "?".to_string() } else { cue }}</span>
                        <span class="slot-t">{move || if shown.get() { el.display_name(&tv.form).to_string() } else { "· · ·".into() }}</span>
                        {move || shown.get().then(|| if missed.with(|m| m.contains(&i)) { icon(I_X) } else { icon(I_CHECK) })}
                    </button>
                </li>
            }
        })
        .collect_view();
    let kind = if whole { format!("Назовите всю группу: {n}") } else { format!("Назовите из этой группы: {n}") };
    view! {
        <div class="flash">
            <div class="flash-face">
                <p class="flash-kind">{kind}</p>
                <h2 class="flash-q" tabindex="-1">{title}</h2>
                {trail(&leaf.path[..leaf.path.len().saturating_sub(1)])}
            </div>
            <ul class="slots cascade">{slots}</ul>
            {move || if shown.get() {
                view! {
                    <p class="slots-hint">"Нажмите на те, что не вспомнили."</p>
                    {go_button("Готово", move || {
                        let grades = all.with_value(|a| a.iter().map(|&i| (i, if missed.with_untracked(|m| m.contains(&i)) { Grade::Again } else { Grade::Good })).collect());
                        done.run(grades);
                    })}
                }.into_any()
            } else {
                go_button("Показать всех", move || shown.set(true))
            }}
        </div>
    }
    .into_any()
}

fn finish_view(ctx: Ctx, form: usize, stats: RwSignal<Stats>, start: Callback<Vec<Step>>) -> AnyView {
    let topic = ctx.topic;
    let tv = &topic.trees[form];
    let day = memory::today();
    let s = stats.get_untracked();
    let (due, left, sure, next, any) = ctx.mem.with_untracked(|m| (due_today(topic, m), new_left(topic, m), remembered(topic, m), m.next_day(day), !m.cards.is_empty()));
    let worked = !s.ok.is_empty() || !s.failed.is_empty();
    let title = if worked { "Занятие окончено" } else { "На сегодня всё" };
    let failed = s
        .failed
        .iter()
        .map(|&i| {
            // с кем путали чаще всего — и по какой развилке их различить
            let el = &topic.els[i];
            let twin = ctx.mem.with_untracked(|m| {
                (0..topic.els.len()).map(|j| (m.mixed(&el.id, &topic.els[j].id), j)).filter(|(n, _)| *n > 0).max_by_key(|(n, _)| *n).map(|(_, j)| j)
            });
            let note = twin.map(|j| format!("путаете с {}", topic.els[j].display_name(&tv.form)));
            view! {
                <li><div>
                    <b>{el.display_name(&tv.form).to_string()}</b>
                    {note.map(|n| view! { <span class="tother">{n}</span> })}
                </div></li>
            }
        })
        .collect_view();
    let has_failed = !s.failed.is_empty();
    let more = due > 0 || left > 0;
    let restart = move |ahead: bool| {
        let steps = ctx.mem.with_untracked(|m| if ahead { plan_ahead(topic, form, m, day) } else { plan(topic, form, m, day) });
        start.run(steps);
    };
    view! {
        <div class="flash finish">
            <h2 class="flash-q" tabindex="-1" aria-live="polite">{title}</h2>
            <ul class="sums cascade">
                {worked.then(|| view! { <li><div><b>{format!("{} из {}", s.ok.len(), s.ok.len() + s.failed.len())}</b><span>"вспомнили с первого раза"</span></div></li> })}
                {(s.fresh > 0).then(|| view! { <li><div><b>{s.fresh}</b><span>"новых за занятие"</span></div></li> })}
                <li><div><b>{format!("≈ {sure} из {}", topic.els.len())}</b><span>"держатся в памяти сейчас"</span></div></li>
            </ul>
            {has_failed.then(|| view! { <p class="flash-kind">"Вернутся завтра"</p><ul class="again cascade">{failed}</ul> })}
            {next.map(|(d, n)| view! { <p class="flash-other tight">{format!("Следующее повторение — {}: {}.", days_word(d - day), plural(n, "термин", "термина", "терминов"))}</p> })}
        </div>
        <div class="flash-actions study-actions">
            {more.then(|| view! { <button class="btn primary" data-k="go" on:click=move |_| restart(false)>{if due > 0 { "Продолжить повторение" } else { "Взять новую группу" }} {icon(I_NEXT)}</button> })}
            {(!more && any).then(|| view! { <button class="btn" on:click=move |_| restart(true)>"Повторить раньше срока"</button> })}
            <a class="btn" href=mode_href(&topic.slug, Mode::Map)>"Карта"</a>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(t: &'static Topic, name: &str) -> usize {
        t.els.iter().position(|e| e.lat == name).unwrap()
    }
    fn microbes() -> &'static Topic {
        topics().iter().find(|t| t.slug == "vozbuditeli-zadachnik").unwrap()
    }

    /// Устный ответ: у каждого термина темы с планом есть текст на каждый пункт, номер вопроса и источники.
    #[test]
    fn oral_answers_follow_the_plan() {
        let oral: Vec<_> = topics().iter().filter(|t| t.els.iter().any(|e| !e.ans.is_empty())).collect();
        assert!(oral.iter().any(|t| t.slug == "istoriya") && oral.iter().any(|t| t.slug == "mikroskopiya"));
        for t in oral {
            assert!(t.has_char() && !t.has_quiz(), "{}: «Ответ» без «Теста»", t.slug);
            for e in &t.els {
                assert_eq!(e.ans.len() + 1, t.points.len(), "{}: пунктов в ответе не столько, сколько в плане", e.id);
                assert!(e.ans.iter().all(|a| !a.trim().is_empty()), "{}: пустой пункт", e.id);
                assert!(!e.q.is_empty() && !e.srcs.is_empty(), "{}: нет вопроса или источника", e.id);
                assert!(e.srcs.iter().all(|l| l.url.starts_with("http") && !l.name.is_empty()), "{}: плохая ссылка", e.id);
            }
        }
    }

    /// Описание — главный вопрос о термине: оно есть у всех и не называет ответ.
    #[test]
    fn new_topics_can_be_asked_by_description() {
        for t in topics().iter().filter(|t| ["istoriya", "mikroskopiya"].contains(&t.slug.as_str())) {
            for (i, e) in t.els.iter().enumerate() {
                assert!(def_works(t, "rus", i), "{}: описание выдаёт название", e.id);
            }
        }
    }

    /// Ученик занимается 90 дней и ошибается в каждом пятом ответе: выучить нужно всё, без завалов и поломок.
    #[test]
    fn ninety_days_cover_every_term() {
        for t in topics() {
            for form in 0..t.trees.len() {
                let (tv, lv) = (&t.trees[form], leaves(t, form));
                let mut mem = Memory::default();
                let mut kinds = HashSet::new();
                let mut n = 0u32;
                for day in 0..90 {
                    let steps = plan(t, form, &mem, day);
                    assert!(steps.len() <= 2 * MAX_REVIEWS, "{}: слишком длинное занятие", t.slug);
                    for s in steps {
                        kinds.insert(format!("{:?}", s.kind));
                        assert!(!s.els.is_empty() && s.els.iter().all(|i| lv[s.leaf].els.contains(i)));
                        if matches!(s.kind, Kind::Cue | Kind::Def | Kind::Member) {
                            let (opts, right) = choices(t, tv, &mem, s.els[0], s.kind);
                            let mates = opts.iter().filter(|i| lv[s.leaf].els.contains(i)).count();
                            assert!(s.kind != Kind::Member || mates == 1, "верный ответ должен быть один");
                            assert_eq!(opts[right], s.els[0]);
                            assert_eq!(opts.iter().collect::<HashSet<_>>().len(), 4);
                        }
                        if s.kind != Kind::Intro {
                            for i in s.els {
                                n += 1;
                                mem.review(&t.els[i].id, if n % 5 == 0 { Grade::Again } else { Grade::Good }, day);
                            }
                        }
                    }
                }
                assert_eq!(new_left(t, &mem), 0, "{}: остались невыученные", t.slug);
                let late = t.els.iter().filter(|e| mem.is_due(&e.id, 80)).count();
                assert!(late <= t.els.len() / 3, "{}: завал {late}", t.slug);
                assert!(kinds.contains("Walk") && kinds.contains("Member") && kinds.contains("Group") && kinds.contains("Recall"), "{kinds:?}");
            }
        }
    }

    #[test]
    fn a_new_group_walks_the_tree_only_once() {
        for t in topics() {
            let steps = plan(t, 0, &Memory::default(), 0);
            for l in steps.iter().filter(|s| s.kind == Kind::Intro).map(|s| s.leaf) {
                assert_eq!(steps.iter().filter(|s| s.leaf == l && s.kind == Kind::Walk).count(), 1);
            }
        }
    }

    #[test]
    fn methods_are_practised_step_by_step() {
        let t = topics().iter().find(|t| t.slug == "okraski").unwrap();
        assert!(t.els.iter().all(|e| !e.steps.is_empty() && !e.why.is_empty()));
        let mut mem = Memory::default();
        let mut asked = HashMap::<usize, usize>::new();
        for day in 0..90 {
            let steps = plan(t, 0, &mem, day);
            assert!(steps.len() <= 20, "занятие слишком длинное: {}", steps.len());
            for s in steps {
                if s.kind == Kind::Steps {
                    assert!(steps_work(&t.els[s.els[0]]));
                    *asked.entry(s.els[0]).or_default() += 1;
                }
                if s.kind != Kind::Intro {
                    s.els.iter().for_each(|&i| mem.review(&t.els[i].id, Grade::Good, day));
                }
            }
        }
        for (i, el) in t.els.iter().enumerate().filter(|(_, e)| steps_work(e)) {
            assert!(asked.get(&i).is_some_and(|n| *n >= 1), "порядок шагов не спросили: {}", el.short);
        }
        let total: usize = asked.values().sum();
        assert!(total >= 2 * asked.len(), "порядок шагов почти не повторяется: {total}");
    }

    #[test]
    fn walking_the_forks_leads_to_the_group() {
        for t in topics() {
            for (f, tv) in t.trees.iter().enumerate() {
                for leaf in leaves(t, f) {
                    let path: Vec<String> = forks(&tv.tree.root, &leaf.code).iter().map(|k| k.options[k.right].clone()).collect();
                    assert_eq!(path, leaf.path);
                }
            }
        }
    }

    #[test]
    fn contrast_shows_the_fork_that_separates() {
        let t = microbes();
        let tv = &t.trees[0];
        let c = contrast(t, tv, el(t, "Bacillus anthracis"), el(t, "Clostridium botulinum")).unwrap();
        assert_eq!(c.question, "вид оканчивается на «-um»?");
        assert_ne!(c.a, c.b);
        let same = contrast(t, tv, el(t, "Clostridium tetani"), el(t, "Clostridium novyi")).unwrap();
        assert_eq!((same.a.as_str(), same.b.as_str()), ("Ти", "Но"));
    }

    #[test]
    fn choices_prefer_what_was_mixed_up() {
        let t = microbes();
        let (a, b) = (el(t, "Bacillus anthracis"), el(t, "Neisseria meningitidis"));
        let mut mem = Memory::default();
        mem.mix(&t.els[a].id, &t.els[b].id);
        for _ in 0..20 {
            assert!(choices(t, &t.trees[0], &mem, a, Kind::Def).0.contains(&b));
        }
    }

    #[test]
    fn typing_forgives_slips_but_not_another_species() {
        let t = microbes();
        let i = el(t, "Bacillus anthracis");
        let check = |s: &str| check_typed(t, "lat", i, s);
        assert_eq!(check(" bacillus Anthracis "), Typed::Exact);
        assert_eq!(check("B. anthracis"), Typed::Exact);
        assert_eq!(check("bacilus antracis"), Typed::Typo);
        assert_eq!(check("Clostridium tetani"), Typed::Wrong(Some(el(t, "Clostridium tetani"))));
        assert_eq!(check(""), Typed::Wrong(None));
        // виды, которые отличаются парой букв, не должны засчитываться друг за друга
        for a in 0..t.els.len() {
            for b in (0..t.els.len()).filter(|b| *b != a) {
                assert!(matches!(check_typed(t, "lat", a, &t.els[b].lat), Typed::Wrong(_)), "{} ≈ {}", t.els[a].lat, t.els[b].lat);
            }
        }
    }

    #[test]
    fn definition_questions_do_not_give_the_answer_away() {
        assert!(leaks("Бруцеллёзная живая вакцина", "профилактика бруцеллеза"));
        assert!(!leaks("Bacillus anthracis", "Сибирская язва"));
    }
}
