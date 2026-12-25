//! Настоящие фотографии: снимки под микроскопом, посевы, предметы из мнемоник.
//! Описание снимков — `<тема>/картинки/фото.json`, сами файлы — `<тема>/картинки/фото/`.
//! Плитка со снимком открывает его крупно; там же автор, лицензия и ссылка на источник.
//! Движение описано в style.css, раздел «Снимки».

use crate::*;
use leptos::html;

/// Сколько длится закрытие (style.css, `#photo[data-leave]`).
const LEAVE_MS: u64 = 220;

#[derive(Deserialize)]
pub struct Photo {
    pub file: String,
    /// id термина, к которому относится снимок
    #[serde(default)]
    pub term: String,
    /// что видно на снимке
    pub what: String,
    /// подробное описание для незрячих
    pub alt: String,
    /// вид или предмет на снимке, как назван в источнике
    pub shown: String,
    /// false — на снимке близкий вид: подлинного снимка в открытых архивах нет
    #[serde(default = "yes")]
    pub exact: bool,
    pub author: String,
    pub license: String,
    #[serde(default)]
    pub license_url: Option<String>,
    pub page: String,
}

fn yes() -> bool {
    true
}

/// Плитка группы: снимок и короткая жёлтая подпись под него.
#[derive(Deserialize)]
pub struct Tile {
    pub file: String,
    pub label: String,
}

#[derive(Deserialize, Default)]
pub struct Photos {
    #[serde(default)]
    pub photos: Vec<Photo>,
    /// код группы («root» — все термины) → её снимки
    #[serde(default)]
    pub groups: HashMap<String, Vec<Tile>>,
}

impl Photos {
    pub fn get(&self, file: &str) -> Option<&Photo> {
        self.photos.iter().find(|p| p.file == file)
    }

    /// Снимки термина: первый — самый узнаваемый.
    pub fn of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Photo> {
        self.photos.iter().filter(move |p| p.term == id)
    }

    /// Снимки группы. Если они не подобраны вручную, у конечной группы это первые снимки её терминов
    /// с подписью — частью мнемоники.
    pub fn group(&self, code: &str, node: &Node) -> Vec<(&Photo, String)> {
        let name = if code.is_empty() { "root" } else { code };
        if let Some(tiles) = self.groups.get(name) {
            return tiles.iter().filter_map(|t| Some((self.get(&t.file)?, t.label.clone()))).collect();
        }
        mnemonic_order(node)
            .iter()
            .filter_map(|id| {
                let photo = self.photos.iter().find(|p| p.term == *id)?;
                Some((photo, node.key.get(id).map(sval).unwrap_or_default()))
            })
            .collect()
    }
}

/// Открытый крупно снимок: адрес файла и описание.
#[derive(Clone, Copy)]
pub struct PhotoState(pub RwSignal<Option<(&'static Topic, &'static Photo)>>);

fn src(topic: &Topic, photo: &Photo) -> String {
    format!("{}/pics/{}", topic.slug, photo.file)
}

/// Плитка. Место занято заранее (aspect-ratio), поэтому раскрытие не прыгает.
fn tile(topic: &'static Topic, photo: &'static Photo, label: String, caption: bool) -> impl IntoView {
    let PhotoState(open) = expect_context::<PhotoState>();
    let show = move |ev: leptos::ev::MouseEvent| {
        if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
            let img = el.query_selector("img").ok().flatten().unwrap_or(el);
            // отсюда снимок вылетает к середине экрана и сюда же возвращается
            FROM.with(|f| *f.borrow_mut() = Some(img));
        }
        open.set(Some((topic, photo)));
    };
    view! {
        <button class="shot" on:click=show aria-label=format!("Открыть снимок крупно: {}", photo.alt)>
            <img src=src(topic, photo) alt="" width="800" height="600" loading="lazy" decoding="async"/>
            {(!label.is_empty()).then(|| view! { <span class="cue">{label}</span> })}
            {caption.then(|| view! { <span class="shot-t">{photo.what.clone()}</span> })}
            {(!photo.exact).then(|| view! { <span class="shot-n">"На снимке "<i>{photo.shown.clone()}</i></span> })}
        </button>
    }
}

/// Снимки группы на карте, с частями мнемоники.
pub fn group_shots(topic: &'static Topic, tiles: Vec<(&'static Photo, String)>) -> AnyView {
    let class = if tiles.len() == 1 { "shots one" } else { "shots" };
    view! { <div class=class>{tiles.into_iter().map(|(p, label)| tile(topic, p, label, false)).collect_view()}</div> }.into_any()
}

/// Снимки одного термина, с подписями «что видно».
pub fn term_shots(topic: &'static Topic, id: &'static str) -> Option<AnyView> {
    let list: Vec<&'static Photo> = topic.photos.of(id).collect();
    let class = if list.len() == 1 { "shots one" } else { "shots" };
    (!list.is_empty()).then(|| {
        view! { <div class=class>{list.into_iter().map(|p| tile(topic, p, String::new(), true)).collect_view()}</div> }.into_any()
    })
}

thread_local!(static FROM: std::cell::RefCell<Option<web_sys::Element>> = const { std::cell::RefCell::new(None) });

/// Сдвиг и масштаб, при которых крупный снимок лежит ровно на своей плитке.
fn start_style(frame: &web_sys::Element) -> Option<String> {
    let from = FROM.with(|f| f.borrow().as_ref().map(|e| e.get_bounding_client_rect()))?;
    let to = frame.get_bounding_client_rect();
    if from.width() < 1.0 || to.width() < 1.0 {
        return None;
    }
    let dx = from.left() + from.width() / 2.0 - to.left() - to.width() / 2.0;
    let dy = from.top() + from.height() / 2.0 - to.top() - to.height() / 2.0;
    Some(format!("--dx:{dx:.1}px;--dy:{dy:.1}px;--s:{:.4}", from.width() / to.width()))
}

/// Снимок крупно, поверх страницы.
#[component]
pub fn PhotoDialog() -> impl IntoView {
    let PhotoState(open) = expect_context::<PhotoState>();
    let dialog = NodeRef::<html::Dialog>::new();
    let frame = NodeRef::<html::Div>::new();
    // пока окно закрывается, снимок остаётся на месте
    let shown = RwSignal::new(None::<(&'static Topic, &'static Photo)>);
    let close = move || open.set(None);

    Effect::new(move |_| {
        let now = open.get();
        let Some(node) = dialog.get() else { return };
        if now.is_some() {
            shown.set(now);
            request_animation_frame(move || {
                let (Some(node), Some(frame)) = (dialog.get_untracked(), frame.get_untracked()) else { return };
                let _ = node.remove_attribute("data-leave");
                let _ = node.remove_attribute("style");
                if !node.open() {
                    // браузер мог закрыть окно сам, без нашего движения
                    let _ = node.remove_attribute("data-open");
                    let _ = node.show_modal();
                    let _ = node.focus();
                }
                if let Some(style) = start_style(&frame) {
                    let _ = node.set_attribute("style", &style);
                }
                // Браузер должен увидеть снимок на месте плитки, иначе движения не будет.
                let _ = frame.get_bounding_client_rect();
                let _ = node.set_attribute("data-open", "");
            });
        } else if node.open() {
            let _ = node.set_attribute("data-leave", "");
            let _ = node.remove_attribute("data-open");
            set_timeout(
                move || {
                    if open.get_untracked().is_none() {
                        if let Some(node) = dialog.get_untracked() {
                            let _ = node.remove_attribute("data-leave");
                            node.close();
                        }
                    }
                },
                std::time::Duration::from_millis(if reduced_motion() { 0 } else { LEAVE_MS }),
            );
        }
    });

    let body = move || {
        shown.get().map(|(topic, p)| {
            let license = match &p.license_url {
                Some(url) => view! { <a href=url.clone() target="_blank" rel="noopener noreferrer">{p.license.clone()}</a> }.into_any(),
                None => view! { <span>{p.license.clone()}</span> }.into_any(),
            };
            view! {
                <div class="ph-move">
                    <div class="ph-frame"><img src=src(topic, p) alt=p.alt.clone() width="800" height="600"/></div>
                </div>
                <figcaption class="ph-cap">
                    <p class="ph-what">{p.what.clone()}</p>
                    <p class="ph-shown">
                        {if p.exact { "На снимке: " } else { "Близкий вид, подлинного снимка в открытых архивах нет. На снимке: " }}
                        <i>{p.shown.clone()}</i>
                    </p>
                    <p class="ph-src">
                        <span>{format!("Автор: {}", p.author)}</span>
                        {license}
                        <a href=p.page.clone() target="_blank" rel="noopener noreferrer">"Источник"</a>
                    </p>
                </figcaption>
            }
        })
    };

    view! {
        <dialog
            node_ref=dialog
            id="photo"
            aria-label="Снимок"
            tabindex="-1"
            on:cancel=move |ev: web_sys::Event| { ev.prevent_default(); close(); }
            on:close=move |_| close()
            // клавиши ответов («знал», «дальше») под открытым снимком не срабатывают
            on:keydown=move |ev| ev.stop_propagation()
        >
            <div class="veil" on:click=move |_| close()></div>
            <figure class="ph">
                <div class="ph-place" node_ref=frame aria-hidden="true"></div>
                {body}
            </figure>
            <button class="menu-btn ph-x" aria-label="Закрыть снимок" on:click=move |_| close()>{icon(I_X)}</button>
        </dialog>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes<'a>(n: &'a Node, code: String, out: &mut Vec<(String, &'a Node)>) {
        for (i, c) in n.children.iter().enumerate() {
            nodes(c, child_code(&code, i), out);
        }
        out.push((code, n));
    }

    #[test]
    fn photos_match_the_tree() {
        for t in topics() {
            let mut all = Vec::new();
            nodes(&t.trees[0].tree.root, String::new(), &mut all);
            for p in t.photos.photos.iter().filter(|p| !p.term.is_empty()) {
                assert!(t.idx.contains_key(&p.term), "{}: нет термина {}", p.file, p.term);
            }
            for (code, tiles) in &t.photos.groups {
                assert!(all.iter().any(|(c, _)| c == code || (c.is_empty() && code == "root")), "нет группы {code}");
                for tile in tiles {
                    assert!(t.photos.get(&tile.file).is_some(), "группа {code}: нет снимка {}", tile.file);
                }
            }
        }
    }

    #[test]
    fn every_group_of_microbes_is_illustrated() {
        let t = topics().iter().find(|t| t.slug == "vozbuditeli-zadachnik").unwrap();
        let mut all = Vec::new();
        nodes(&t.trees[0].tree.root, String::new(), &mut all);
        for (code, node) in all {
            let tiles = t.photos.group(&code, node);
            assert!(!tiles.is_empty(), "группа {code} без снимков");
            assert!(tiles.iter().all(|(_, label)| !label.is_empty()), "группа {code}: снимок без подписи");
        }
    }
}
