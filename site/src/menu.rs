//! Меню разделов: раскрывается из левого верхнего угла поверх страницы.
//! Пункты вылетают из угла по дуге и проявляются из размытия, три чёрточки складываются в крестик.
//! Движение описано в style.css, раздел «Меню».

use crate::*;
use leptos::html;

/// Сколько длится закрытие (style.css: `dialog .unfold`, `.bloom`, `.veil`).
const LEAVE_MS: u64 = 220;

#[derive(Clone, Copy)]
pub struct MenuState(pub RwSignal<bool>);

pub fn bars() -> impl IntoView {
    view! { <span class="bars" aria-hidden="true"><i></i><i></i><i></i></span> }
}

/// Кнопка «три чёрточки» слева вверху.
#[component]
pub fn MenuButton() -> impl IntoView {
    let MenuState(open) = expect_context::<MenuState>();
    view! {
        <button id="menu-button" class="menu-btn" aria-label="Меню" aria-haspopup="dialog" aria-expanded=move || open.get().to_string() on:click=move |_| open.set(true)>
            {bars()}
        </button>
    }
}

struct Item {
    href: String,
    label: String,
    icon: &'static [&'static str],
    here: bool,
    small: bool,
    due: usize,
}

fn items(slug: &str, mode: Mode) -> Vec<Item> {
    let mut out = Vec::new();
    let current = topics().iter().find(|t| t.slug == slug);
    if let Some(t) = current {
        let due = learn::due_today(t, &load_memory(t));
        out.extend(topic_modes(t).into_iter().map(|(m, label, icon)| Item {
            href: mode_href(&t.slug, m),
            label: label.to_string(),
            icon,
            here: m == mode,
            small: false,
            due: if m == Mode::Learn { due } else { 0 },
        }));
    }
    out.push(Item { href: "#/".into(), label: "Все темы".into(), icon: I_GRID, here: current.is_none(), small: current.is_some(), due: 0 });
    out.extend(topics().iter().filter(|t| t.slug != slug).map(|t| Item {
        href: mode_href(&t.slug, Mode::Learn),
        label: t.title.clone(),
        icon: I_BOOK,
        here: false,
        small: current.is_some(),
        due: learn::due_today(t, &load_memory(t)),
    }));
    out
}

#[component]
pub fn Menu(slug: Memo<String>, mode: Memo<Mode>) -> impl IntoView {
    let MenuState(open) = expect_context::<MenuState>();
    let dialog = NodeRef::<html::Dialog>::new();
    // Список собирается при открытии и не меняется, пока меню складывается: ничего не мигает напоследок.
    let list = RwSignal::new(Vec::<Item>::new());
    let close = move || open.set(false);

    Effect::new(move |_| {
        let is_open = open.get();
        let Some(node) = dialog.get() else { return };
        if is_open {
            list.set(items(&slug.get_untracked(), mode.get_untracked()));
            if !node.open() {
                // браузер мог закрыть окно сам, без нашего движения
                let _ = node.remove_attribute("data-open");
                let _ = node.show_modal();
                let _ = node.focus();
            }
            // Браузер должен увидеть закрытое состояние, иначе движения не будет.
            request_animation_frame(move || {
                if let Some(node) = dialog.get_untracked() {
                    let _ = node.get_bounding_client_rect();
                    let _ = node.set_attribute("data-open", "");
                }
            });
        } else if node.open() {
            let _ = node.remove_attribute("data-open");
            // Таймер, а не transitionend: без движения это событие может не прийти.
            set_timeout(
                move || {
                    if !open.get_untracked() {
                        if let Some(node) = dialog.get_untracked() {
                            node.close();
                        }
                    }
                },
                std::time::Duration::from_millis(if reduced_motion() { 0 } else { LEAVE_MS }),
            );
        }
    });

    let rows = move || {
        list.with(|l| {
            let n = l.len();
            let rows = l
                .iter()
                .enumerate()
                .map(|(i, it)| {
                    let divider = it.small && i > 0 && !l[i - 1].small;
                    let due = it.due;
                    view! {
                        <li class="unfold" class:small=it.small class:divider=divider style=format!("--i:{i}")>
                            <a href=it.href.clone() aria-current=it.here.then_some("page") on:click=move |_| close()>
                                <span class="m-ic">{icon(it.icon)}</span>
                                <span class="m-l">{it.label.clone()}</span>
                                {(due > 0).then(|| view! { <span class="m-due" aria-label=format!("повторить сегодня: {due}")>{due}</span> })}
                            </a>
                        </li>
                    }
                })
                .collect_view();
            view! { <ul style=format!("--count:{n}")>{rows}</ul> }
        })
    };

    view! {
        <dialog
            node_ref=dialog
            id="menu"
            aria-label="Меню"
            tabindex="-1"
            on:cancel=move |ev: web_sys::Event| { ev.prevent_default(); close(); }
            on:close=move |_| close()
            // клавиши ответов под открытым меню не срабатывают
            on:keydown=move |ev| ev.stop_propagation()
        >
            <div class="veil" on:click=move |_| close()></div>
            <span class="bloom" aria-hidden="true"></span>
            <div class="menu-in">
                <div class="menu-top">
                    <button class="menu-btn" aria-label="Закрыть меню" on:click=move |_| close()>{bars()}</button>
                </div>
                <nav aria-label="Разделы">{rows}</nav>
            </div>
        </dialog>
    }
}
