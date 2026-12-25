//! Память: когда и что повторять.
//!
//! Для каждого термина хранится, сколько дней он продержится в памяти (`s`) и насколько он труден (`d`).
//! Расчёт — открытый алгоритм FSRS-5 со стандартными коэффициентами: термин возвращается,
//! когда вероятность вспомнить его падает примерно до 90 %.
//! Здесь только вычисления без браузера, поэтому их проверяет `cargo test`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grade {
    /// не вспомнил
    Again = 1,
    /// вспомнил с трудом
    Hard = 2,
    /// вспомнил
    Good = 3,
}

const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925, 1.9395, 0.11, 0.29605,
    2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const FACTOR: f64 = 19.0 / 81.0;
const MAX_DAYS: f64 = 365.0;
/// С какой прочности (в днях) термин считается закрепившимся.
pub const FIRM: f64 = 2.0;

/// Дни считаются целыми: номер дня по местному времени.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Card {
    pub s: f64,
    pub d: f64,
    pub last: i64,
    pub due: i64,
    pub reps: u32,
    pub lapses: u32,
}

fn first_difficulty(g: Grade) -> f64 {
    (W[4] - (W[5] * (g as u8 as f64 - 1.0)).exp() + 1.0).clamp(1.0, 10.0)
}

fn next_difficulty(d: f64, g: Grade) -> f64 {
    let moved = d - W[6] * (g as u8 as f64 - 3.0) * (10.0 - d) / 9.0;
    let easy = (W[4] - (W[5] * 3.0).exp() + 1.0).clamp(1.0, 10.0);
    (W[7] * easy + (1.0 - W[7]) * moved).clamp(1.0, 10.0)
}

impl Card {
    fn first(g: Grade, today: i64) -> Self {
        let mut c = Card { s: W[g as usize - 1], d: first_difficulty(g), last: today, due: today, reps: 1, lapses: u32::from(g == Grade::Again) };
        c.schedule(g, today);
        c
    }

    /// Забытое возвращается завтра, остальное — когда вероятность вспомнить упадёт до 90 %.
    fn schedule(&mut self, g: Grade, today: i64) {
        self.last = today;
        self.due = today + if g == Grade::Again { 1 } else { self.s.round().clamp(1.0, MAX_DAYS) as i64 };
    }

    /// Вероятность вспомнить термин сегодня: 1 — сразу после повторения, дальше падает.
    pub fn recall(&self, today: i64) -> f64 {
        let t = (today - self.last).max(0) as f64;
        (1.0 + FACTOR * t / self.s).powf(-0.5)
    }

    fn review(&mut self, g: Grade, today: i64) {
        self.reps += 1;
        self.lapses += u32::from(g == Grade::Again);
        if today <= self.last {
            // Второй раз за день: верный ответ срок не удлиняет (зубрёжка подряд не растит память), ошибка — укорачивает.
            if g == Grade::Again {
                self.s = (self.s * (W[17] * (1.0 - 3.0 + W[18])).exp()).max(0.1);
                self.d = next_difficulty(self.d, g);
                self.schedule(g, today);
            }
            return;
        }
        let r = self.recall(today);
        self.s = if g == Grade::Again {
            let s = W[11] * self.d.powf(-W[12]) * ((self.s + 1.0).powf(W[13]) - 1.0) * (W[14] * (1.0 - r)).exp();
            s.min(self.s)
        } else {
            let hard = if g == Grade::Hard { W[15] } else { 1.0 };
            self.s * (W[8].exp() * (11.0 - self.d) * self.s.powf(-W[9]) * ((W[10] * (1.0 - r)).exp() - 1.0) * hard + 1.0)
        }
        .clamp(0.1, MAX_DAYS);
        self.d = next_difficulty(self.d, g);
        self.schedule(g, today);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Memory {
    #[serde(default)]
    pub cards: HashMap<String, Card>,
    /// какие термины путали: «id|id» → сколько раз
    #[serde(default)]
    pub mixups: HashMap<String, u32>,
}

fn pair(a: &str, b: &str) -> String {
    if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

impl Memory {
    pub fn review(&mut self, id: &str, g: Grade, today: i64) {
        match self.cards.get_mut(id) {
            Some(c) => c.review(g, today),
            None => {
                self.cards.insert(id.to_string(), Card::first(g, today));
            }
        }
    }

    /// Термин уже отмечали «не знал» в старых режимах: вернуть его сегодня.
    pub fn seed_weak(&mut self, id: &str, today: i64) {
        if !self.cards.contains_key(id) {
            let mut c = Card::first(Grade::Again, today - 1);
            c.due = today;
            self.cards.insert(id.to_string(), c);
        }
    }

    pub fn mix(&mut self, a: &str, b: &str) {
        if a != b {
            *self.mixups.entry(pair(a, b)).or_insert(0) += 1;
        }
    }

    pub fn mixed(&self, a: &str, b: &str) -> u32 {
        self.mixups.get(&pair(a, b)).copied().unwrap_or(0)
    }

    pub fn is_due(&self, id: &str, today: i64) -> bool {
        self.cards.get(id).is_some_and(|c| c.due <= today)
    }

    pub fn recall(&self, id: &str, today: i64) -> f64 {
        self.cards.get(id).map_or(0.0, |c| c.recall(today))
    }

    /// То же, но только что забытый термин не считается: до первого верного ответа в другой раз он непрочен.
    pub fn held(&self, id: &str, today: i64) -> f64 {
        self.cards.get(id).filter(|c| c.s >= FIRM).map_or(0.0, |c| c.recall(today))
    }

    /// Ближайший день повторения после сегодняшнего и сколько терминов на него выпало.
    pub fn next_day(&self, today: i64) -> Option<(i64, usize)> {
        let day = self.cards.values().map(|c| c.due).filter(|d| *d > today).min()?;
        Some((day, self.cards.values().filter(|c| c.due == day).count()))
    }
}

/// Номер сегодняшнего дня. День начинается в 4 утра: ночное занятие относится к прошедшему дню.
#[cfg(target_arch = "wasm32")]
pub fn today() -> i64 {
    let now = js_sys::Date::new_0();
    let local = now.get_time() - now.get_timezone_offset() * 60_000.0;
    ((local - 4.0 * 3_600_000.0) / 86_400_000.0).floor() as i64
}
#[cfg(not(target_arch = "wasm32"))]
pub fn today() -> i64 {
    20_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_answers_stretch_intervals() {
        let mut m = Memory::default();
        let (mut day, mut prev) = (0, 0);
        for _ in 0..6 {
            m.review("a", Grade::Good, day);
            let gap = m.cards["a"].due - day;
            assert!(gap > prev || gap == MAX_DAYS as i64, "срок должен расти: {prev} → {gap}");
            prev = gap;
            day = m.cards["a"].due;
        }
        assert!(prev > 60);
    }

    #[test]
    fn recall_at_due_day_is_about_ninety_percent() {
        let mut m = Memory::default();
        m.review("a", Grade::Good, 0);
        m.review("a", Grade::Good, m.cards["a"].due);
        let c = &m.cards["a"];
        assert!((c.recall(c.due) - 0.9).abs() < 0.02, "{}", c.recall(c.due));
        assert_eq!(c.recall(c.last), 1.0);
    }

    #[test]
    fn forgetting_brings_the_term_back_soon() {
        let mut m = Memory::default();
        for _ in 0..4 {
            let day = m.cards.get("a").map_or(0, |c| c.due);
            m.review("a", Grade::Good, day);
        }
        let before = m.cards["a"].clone();
        m.review("a", Grade::Again, before.due);
        let after = &m.cards["a"];
        assert!(after.s < before.s / 2.0);
        assert!(after.d > before.d);
        assert_eq!(after.lapses, 1);
        assert_eq!(after.due, before.due + 1);
    }

    #[test]
    fn hard_is_shorter_than_good() {
        let run = |g| {
            let mut m = Memory::default();
            m.review("a", Grade::Good, 0);
            m.review("a", g, 3);
            m.cards["a"].due
        };
        assert!(run(Grade::Hard) < run(Grade::Good));
    }

    #[test]
    fn cramming_on_one_day_does_not_help() {
        let mut m = Memory::default();
        m.review("a", Grade::Good, 0);
        let due = m.cards["a"].due;
        for _ in 0..10 {
            m.review("a", Grade::Good, 0);
        }
        assert_eq!(m.cards["a"].due, due);
        m.review("a", Grade::Again, 0);
        assert!(m.cards["a"].due < due);
        assert_eq!(m.cards["a"].due, 1);
    }

    #[test]
    fn weak_terms_from_old_modes_are_due_today() {
        let mut m = Memory::default();
        m.seed_weak("a", 10);
        assert!(m.is_due("a", 10));
        m.review("b", Grade::Good, 10);
        let kept = m.cards["b"].clone();
        m.seed_weak("b", 10);
        assert_eq!(m.cards["b"], kept);
    }

    #[test]
    fn forgotten_terms_are_not_counted_as_known() {
        let mut m = Memory::default();
        m.review("a", Grade::Again, 0);
        m.review("b", Grade::Good, 0);
        assert_eq!((m.held("a", 0), m.held("b", 0), m.held("c", 0)), (0.0, 1.0, 0.0));
    }

    #[test]
    fn mixups_do_not_depend_on_order() {
        let mut m = Memory::default();
        m.mix("1", "2");
        m.mix("2", "1");
        m.mix("1", "1");
        assert_eq!(m.mixed("1", "2"), 2);
        assert_eq!(m.mixups.len(), 1);
    }

    #[test]
    fn progress_survives_saving() {
        let mut m = Memory::default();
        m.review("a", Grade::Hard, 5);
        m.mix("a", "b");
        let copy: Memory = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(copy, m);
    }
}
