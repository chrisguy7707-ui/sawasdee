//! The application: state, saving, and every screen.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Datelike;
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, Key, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use serde::{Deserialize, Serialize};

use crate::audio::Audio;
use crate::data::{tone_of, CONSONANTS, LESSONS_PER_UNIT, TONES, TONE_RULES, UNITS, VOWELS};
use crate::kit::*;
use crate::notify;
use crate::lesson::{self, Body, Exercise, LessonKind, Rng};

/// Right answers in a row that take a question out of the mistake notebook.
const GRADUATE: u8 = 2;
/// Google Play build: units 1..=FREE_UNITS are free, the rest need the one-time purchase.
const FREE_UNITS: usize = 2;

/// The app's version (from the project settings).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const STORE_KEY: &str = "progress_v1";

/// Where the voice-comparison practice is.
#[derive(Clone, Copy, PartialEq)]
enum RecUi {
    Idle,
    /// Recording since this time (seconds).
    Recording(f64),
    /// A recording of the learner exists and can be played.
    Have,
}

const BACKUP_HEADER: &str = "SAWASDEE-BACKUP-1";

fn today() -> i32 {
    chrono::Local::now().date_naive().num_days_from_ce()
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------- saved progress

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Progress {
    pub done: Vec<u8>,
    pub xp_total: u32,
    pub xp_by_day: BTreeMap<i32, u32>,
    pub streak: u32,
    pub best_streak: u32,
    pub last_day: i32,
    pub daily_goal: u32,
    pub lessons_done: u32,
    pub perfect_lessons: u32,
    pub muted: bool,
    /// 0 = not chosen yet, 1 = male speech (ครับ/ผม), 2 = female speech (ค่ะ/ฉัน).
    pub gender: u8,
    /// Questions answered wrongly, kept until answered right twice in a row.
    pub notebook: Vec<Mistake>,
    /// Memory of each course word, keyed "unit-word".
    pub stats: BTreeMap<String, WordStat>,
    /// 0 = follow the computer, 1 = light, 2 = dark.
    pub theme: u8,
    /// Daily study reminder: on/off and the time, in minutes after midnight.
    pub reminder_on: bool,
    pub reminder_min: u32,
    /// Words the learner starred in the word list, keyed "unit-word".
    pub starred: Vec<String>,
    /// Memory of each course sentence answered in a test, keyed "unit-sentence" (same schedule as words).
    pub sstats: BTreeMap<String, WordStat>,
    /// Units whose tip card was already shown before the first lesson.
    pub tips_seen: Vec<usize>,
    /// Day a course lesson was last finished, and day another practice (alphabet, tones, dialogue…) was.
    pub lesson_day: i32,
    pub extra_day: i32,
    /// Week (day / 7) in which a missed day was last forgiven: one rest day a week keeps the streak.
    pub rest_week: i32,
    /// Answers to "which tone is this?" questions, by tone name: (right, wrong).
    pub tone_stats: BTreeMap<String, (u32, u32)>,
    /// Google Play build before purchase: units from here on count as not studied, even when a level skip
    /// marked them done, so their words and sentences stay out of reviews and the word list. Not saved.
    #[serde(skip)]
    pub locked_from: Option<usize>,
}

/// One entry of the mistake notebook: a word or a sentence answered wrongly.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Mistake {
    pub unit: usize,
    pub item: usize,
    pub sentence: bool,
    pub wrong: u32,
    /// Right answers in a row since the last mistake.
    pub streak: u8,
    pub last_day: i32,
}

/// How well a word is remembered (simple spaced repetition).
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct WordStat {
    pub level: u8,
    pub due: i32,
    pub right: u32,
    pub wrong: u32,
}

/// Days until a word comes back, by memory level.
const INTERVALS: [i32; 7] = [0, 1, 2, 4, 7, 14, 30];

fn wkey(u: usize, i: usize) -> String {
    format!("{u}-{i}")
}

impl Default for Progress {
    fn default() -> Self {
        Progress {
            done: vec![0; UNITS.len()],
            xp_total: 0,
            xp_by_day: BTreeMap::new(),
            streak: 0,
            best_streak: 0,
            last_day: i32::MIN / 2,
            daily_goal: 20,
            lessons_done: 0,
            perfect_lessons: 0,
            muted: false,
            gender: 0,
            notebook: Vec::new(),
            stats: BTreeMap::new(),
            theme: 0,
            reminder_on: false,
            reminder_min: 20 * 60,
            starred: Vec::new(),
            sstats: BTreeMap::new(),
            tips_seen: Vec::new(),
            lesson_day: 0,
            extra_day: 0,
            rest_week: -1,
            tone_stats: BTreeMap::new(),
            locked_from: None,
        }
    }
}

impl Progress {
    fn fix(&mut self) {
        self.done.resize(UNITS.len(), 0);
        for d in &mut self.done {
            *d = (*d).min(LESSONS_PER_UNIT as u8);
        }
        self.notebook.retain(|m| m.unit < UNITS.len() && if m.sentence { m.item < UNITS[m.unit].sentences.len() } else { m.item < UNITS[m.unit].words.len() });
    }

    pub fn streak_now(&self) -> u32 {
        let t = today();
        if self.last_day == t || self.last_day == t - 1 || (self.last_day == t - 2 && self.rest_ok(t - 1)) {
            self.streak
        } else {
            0
        }
    }

    /// Can the missed `day` be forgiven? One rest day per week (weeks counted from day / 7).
    fn rest_ok(&self, day: i32) -> bool {
        self.rest_week != day.div_euclid(7)
    }

    fn xp_today(&self) -> u32 {
        *self.xp_by_day.get(&today()).unwrap_or(&0)
    }

    /// The unit and lesson the learner is on now (None when the course is finished).
    pub fn current(&self) -> Option<(usize, usize)> {
        self.done.iter().enumerate().find(|(_, d)| (**d as usize) < LESSONS_PER_UNIT).map(|(u, d)| (u, *d as usize))
    }

    fn words_learned(&self) -> usize {
        UNITS
            .iter()
            .enumerate()
            .map(|(u, unit)| {
                let d = self.done[u] as usize;
                if d >= 2 {
                    unit.words.len()
                } else if d == 1 {
                    5.min(unit.words.len())
                } else {
                    0
                }
            })
            .sum()
    }

    fn word_learned(&self, unit: usize, word: usize) -> bool {
        self.locked_from.map(|l| unit < l).unwrap_or(true) && (self.done[unit] as usize) > word / 5
    }

    /// Start at a later level: earlier units count as done (moves forward only).
    fn skip_to(&mut self, first_unit: usize) {
        for u in 0..first_unit.min(UNITS.len()) {
            self.done[u] = LESSONS_PER_UNIT as u8;
        }
    }

    /// Put a wrongly answered word or sentence into the mistake notebook.
    fn note_wrong(&mut self, unit: usize, item: usize, sentence: bool) {
        let t = today();
        if let Some(m) = self.notebook.iter_mut().find(|m| m.unit == unit && m.item == item && m.sentence == sentence) {
            m.wrong += 1;
            m.streak = 0;
            m.last_day = t;
        } else {
            self.notebook.push(Mistake { unit, item, sentence, wrong: 1, streak: 0, last_day: t });
        }
    }

    /// A right answer: returns true when the entry graduates out of the notebook.
    fn note_right(&mut self, unit: usize, item: usize, sentence: bool) -> bool {
        if let Some(pos) = self.notebook.iter().position(|m| m.unit == unit && m.item == item && m.sentence == sentence) {
            let m = &mut self.notebook[pos];
            m.streak += 1;
            if m.streak >= GRADUATE {
                self.notebook.remove(pos);
                return true;
            }
        }
        false
    }

    /// Notebook entries, most needed first.
    fn notebook_order(&self) -> Vec<(usize, usize, bool)> {
        let mut list: Vec<&Mistake> = self.notebook.iter().collect();
        list.sort_by_key(|m| (m.streak, std::cmp::Reverse(m.wrong), m.last_day));
        list.into_iter().map(|m| (m.unit, m.item, m.sentence)).collect()
    }

    fn female(&self) -> bool {
        self.gender == 2
    }

    /// Record an answer for a word.
    fn record(&mut self, (u, i): (usize, usize), right: bool) {
        let st = self.stats.entry(wkey(u, i)).or_insert(WordStat { level: 0, due: today(), right: 0, wrong: 0 });
        Self::schedule(st, right);
    }

    /// Record an answer for a whole sentence (built, translated or written down from listening).
    fn record_sentence(&mut self, u: usize, si: usize, right: bool) {
        let st = self.sstats.entry(wkey(u, si)).or_insert(WordStat { level: 0, due: today(), right: 0, wrong: 0 });
        Self::schedule(st, right);
    }

    /// Sentences due for review today, most needed first (only ones already met in a test).
    fn due_sentences(&self) -> Vec<(usize, usize)> {
        let t = today();
        let mut list: Vec<((u8, i64), (usize, usize))> = self
            .sstats
            .iter()
            .filter(|(_, s)| s.due <= t)
            .filter_map(|(k, s)| {
                let (a, b) = k.split_once('-')?;
                let (u, si) = (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?);
                (u < UNITS.len() && si < UNITS[u].sentences.len() && self.locked_from.map(|l| u < l).unwrap_or(true)).then_some(((s.level, -(s.wrong as i64)), (u, si)))
            })
            .collect();
        list.sort_by_key(|(k, _)| *k);
        list.into_iter().map(|(_, w)| w).collect()
    }

    /// Spaced repetition: a right answer on or after the due day moves the item up a level,
    /// a wrong answer starts it over today.
    fn schedule(st: &mut WordStat, right: bool) {
        let t = today();
        if right {
            st.right += 1;
            if st.due <= t {
                st.level = (st.level + 1).min(INTERVALS.len() as u8 - 1);
                st.due = t + INTERVALS[st.level as usize];
            }
        } else {
            st.wrong += 1;
            st.level = 0;
            st.due = t;
        }
    }

    pub fn stat(&self, u: usize, i: usize) -> Option<&WordStat> {
        self.stats.get(&wkey(u, i))
    }

    /// Learned words in the order they most need practice.
    fn review_order(&self) -> Vec<(usize, usize)> {
        let t = today();
        let mut list: Vec<((bool, u8, i64), (usize, usize))> = Vec::new();
        for (u, unit) in UNITS.iter().enumerate() {
            for i in 0..unit.words.len() {
                if !self.word_learned(u, i) {
                    continue;
                }
                let (due, level, wrong) = match self.stat(u, i) {
                    Some(s) => (s.due <= t, s.level, s.wrong as i64),
                    None => (true, 0, 0),
                };
                list.push(((!due, level, -wrong), (u, i)));
            }
        }
        list.sort_by_key(|(k, _)| *k);
        list.into_iter().map(|(_, w)| w).collect()
    }

    /// How many learned words are due for review today.
    fn due_count(&self) -> usize {
        let t = today();
        UNITS
            .iter()
            .enumerate()
            .flat_map(|(u, unit)| (0..unit.words.len()).map(move |i| (u, i)))
            .filter(|&(u, i)| self.word_learned(u, i) && self.stat(u, i).map(|s| s.due <= t).unwrap_or(true))
            .count()
    }
}

// ---------------------------------------------------------------- lesson run

#[derive(Default)]
struct ExState {
    selected: Option<usize>,
    placed: Vec<usize>,
    m_left: Option<usize>,
    m_right: Option<usize>,
    matched_left: Vec<bool>,
    matched_right: Vec<bool>,
    wrong_pair: Option<(usize, usize, f64)>,
    match_wrong: usize,
    match_bad: Vec<usize>,
    spoke: bool,
    /// Flip card shows its meaning.
    flipped: bool,
}

struct Run {
    kind: LessonKind,
    queue: Vec<(Exercise, bool)>,
    pos: usize,
    first_total: usize,
    first_right: usize,
    mistakes: usize,
    combo: u32,
    st: ExState,
    feedback: Option<bool>,
    started: f64,
    /// Solutions of the questions missed in this lesson, for the summary.
    missed: Vec<String>,
    confirm_quit: bool,
    /// Shown after a right answer that differs from the main one.
    note: Option<String>,
    /// Notebook entries that graduated during this lesson.
    graduated: usize,
    /// First-try result of each question, in order (the placement test reads it).
    results: Vec<bool>,
}

impl Run {
    fn ex(&self) -> &Exercise {
        &self.queue[self.pos].0
    }
}

struct Summary {
    xp: u32,
    accuracy: u32,
    secs: u32,
    practice: bool,
    review: bool,
    streak_up: Option<u32>,
    unit_finished: Option<usize>,
    /// Solutions of questions missed in this lesson.
    missed: Vec<String>,
    mistake_review: bool,
    /// Notebook entries that graduated in this lesson.
    graduated: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Learn,
    Letters,
    Words,
    Practice,
    Profile,
}

struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

pub struct App {
    p: Progress,
    tab: Tab,
    /// Letters tab page: 0 consonants, 1 vowels, 2 tones.
    letters_page: u8,
    /// Choices on the first-run welcome screen.
    welcome_gender: u8,
    welcome_level: usize,
    run: Option<Run>,
    summary: Option<Summary>,
    audio: Audio,
    rng: Rng,
    shot: Option<Shot>,
    toast: Option<(String, f64)>,
    confirm_reset: bool,
    /// Learning-record backup: text typed or pasted on computers, and a backup waiting for "overwrite?".
    backup_input: String,
    /// "Compare my voice" practice on the listen-and-repeat card.
    rec: RecUi,
    rec_key: usize,
    back_polled: f64,
    /// Opened on a demo screen: nothing is saved.
    demo: bool,
    scale_polled: f64,
    zoom: f32,
    /// Pitch shapes (semitones, 60 points) of the native clip and of the learner's recording.
    rec_native: Vec<f32>,
    rec_mine: Vec<f32>,
    backup_pending: Option<Progress>,
    confirm_exit: bool,
    /// Google Play build: the full unlock has been bought (asked from Play at every start)
    owned: bool,
    show_paywall: bool,
    /// the lesson just finished used this week's rest day (said on the summary)
    rest_used: bool,
    welcome_test_hint: bool,
    /// placement test result on screen: right answers per level (기초, 초급, 중급)
    placement: Option<[usize; 3]>,
    /// unit tip card on screen: (unit, start the unit's first lesson after it)
    tip_unit: Option<(usize, bool)>,
    /// word list: 0 = words, 1 = travel phrasebook
    words_mode: u8,
    /// word list filter: 0 = all (by unit), 1 = starred, 2 = weak
    word_filter: u8,
    /// word list: only meanings starting with this Korean initial consonant (index into INITIALS)
    word_initial: Option<usize>,
    /// the next practice uses these words instead of the usual review order (starred-word review)
    practice_focus: Option<Vec<(usize, usize)>>,
    /// scroll the learning path so the current lesson is on screen (at start and after skipping ahead)
    scroll_to_current: bool,
    /// write the record to disk on the next frame (after a lesson), not only every 5 seconds
    save_now: bool,
    paywall_demo: bool,
    buy_state: i32,
    buy_price: String,
    buy_poll: f64,
    theme_applied: bool,
    /// The opening (cover) screen, shown until the learner taps start.
    splash: bool,
    splash_t0: Option<f64>,
    /// Test switch (`--open phone-...`): draw the phone layout in a big window.
    force_narrow: bool,
    frames: u32,
    /// Draws only the app icon (used once to make the Android launcher icon).
    icon_mode: bool,
}

// ---------------------------------------------------------------- fonts

/// Fonts are bundled inside the app, so Thai and Korean look the same on every
/// computer and phone (no system fonts needed).
static KO_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSansKR-Regular.otf");
static KO_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSansKR-Bold.otf");
static TH_VARIABLE: &[u8] = include_bytes!("../assets/fonts/NotoSansThai-Variable.ttf");

fn setup_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8], weight: Option<f32>| {
        let mut fd = egui::FontData::from_static(bytes);
        if let Some(w) = weight {
            fd.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
        }
        defs.font_data.insert(name.to_string(), Arc::new(fd));
    };
    add("th", TH_VARIABLE, Some(450.0));
    add("th_b", TH_VARIABLE, Some(700.0));
    add("ko", KO_REGULAR, None);
    add("ko_b", KO_BOLD, None);
    let defaults = defs.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = vec!["th".to_string(), "ko".to_string()];
    prop.extend(defaults.iter().cloned());
    let mut b = vec!["th_b".to_string(), "ko_b".to_string(), "th".to_string(), "ko".to_string()];
    b.extend(defaults.iter().cloned());
    defs.families.insert(egui::FontFamily::Proportional, prop);
    defs.families.insert(egui::FontFamily::Name("bold".into()), b);
    if let Some(mono) = defs.families.get_mut(&egui::FontFamily::Monospace) {
        mono.extend(["th".to_string(), "ko".to_string()]);
    }
    ctx.set_fonts(defs);
}

/// Apply the light or dark colours to egui's own widgets (tooltips, scroll bars...).
fn apply_theme(ctx: &egui::Context, dark: bool) {
    set_dark(dark);
    let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |s| {
        s.visuals.panel_fill = bg();
        s.visuals.window_fill = surface();
        s.visuals.window_stroke = Stroke::new(1.0, border());
        s.visuals.override_text_color = Some(fg());
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.scroll.bar_width = 8.0;
        s.text_styles.insert(egui::TextStyle::Body, font(15.0));
        s.text_styles.insert(egui::TextStyle::Button, font(15.0));
    });
}

// ---------------------------------------------------------------- app

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>, open: Option<String>) -> Self {
        setup_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, false);
        let mut p: Progress = if shot.is_none() {
            cc.storage.and_then(|s| eframe::get_value(s, STORE_KEY)).unwrap_or_default()
        } else {
            Progress::default()
        };
        p.fix();
        let seed = if shot.is_some() { 7 } else { now_secs() as u64 };
        let muted = p.muted || shot.is_some();
        let mut app = App {
            p,
            tab: Tab::Learn,
            letters_page: 0,
            welcome_gender: 0,
            welcome_level: 0,
            run: None,
            summary: None,
            audio: Audio::new(muted),
            rng: Rng::new(seed),
            shot: shot.map(|path| Shot { path, frames: 0, requested: false, done: Arc::new(AtomicBool::new(false)) }),
            toast: None,
            confirm_reset: false,
            backup_input: String::new(),
            rec: RecUi::Idle,
            rec_key: usize::MAX,
            back_polled: 0.0,
            demo: false,
            scale_polled: -10.0,
            zoom: -1.0, // unknown yet: the first check sets it (a zoom saved by an older session is not trusted)
            rec_native: Vec::new(),
            rec_mine: Vec::new(),
            backup_pending: None,
            confirm_exit: false,
            owned: false,
            show_paywall: false,
            rest_used: false,
            welcome_test_hint: false,
            placement: None,
            tip_unit: None,
            words_mode: 0,
            word_filter: 0,
            word_initial: None,
            practice_focus: None,
            scroll_to_current: true,
            save_now: false,
            paywall_demo: false,
            buy_state: 0,
            buy_price: String::new(),
            buy_poll: -10.0,
            theme_applied: false,
            splash: false,
            splash_t0: None,
            frames: 0,
            icon_mode: open.as_deref() == Some("icon"),
            force_narrow: open.as_deref().map(|o| o.starts_with("phone")).unwrap_or(false),
        };
        app.splash = (app.shot.is_none() && open.is_none()) || open.as_deref() == Some("splash");
        // Screenshots show the app as set up, unless the welcome screen is asked for.
        app.demo = open.is_some();
        app.scroll_to_current = !app.demo;
        if notify::paywall_enabled() && open.is_none() {
            notify::billing_init();
        }
        if app.demo {
            // start from the top of every list, not where the last real session was scrolled to
            cc.egui_ctx.memory_mut(|m| m.data.clear());
        }
        if (app.shot.is_some() || app.demo) && open.as_deref() != Some("welcome") && app.p.gender == 0 {
            app.p.gender = 1;
        }
        // Demo states, used for checking screens.
        if let Some(o) = open.as_deref() {
            // "light:<screen>" draws the screen in the light theme (test pictures)
            let o = match o.strip_prefix("light:") {
                Some(rest) => {
                    app.p.theme = 1;
                    rest
                }
                None => o,
            };
            match o {
                "letters" | "phone-letters" => app.tab = Tab::Letters,
                "dark" => app.p.theme = 2,
                "dark-lesson" => {
                    app.p.theme = 2;
                    app.start(LessonKind::Normal { unit: 0, lesson: 0 }, 0.0);
                    if let Some(run) = app.run.as_mut() {
                        run.pos = 8.min(run.queue.len() - 1);
                        run.st.placed = vec![0, 1];
                    }
                }
                "letters-more" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 1;
                }
                "vowels" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 2;
                }
                "finals" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 3;
                }
                "tones" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 4;
                }
                "tone-rules" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 5;
                }
                "specials" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 6;
                }
                "digits" => {
                    app.tab = Tab::Letters;
                    app.letters_page = 7;
                }
                "words" => {
                    app.tab = Tab::Words;
                    for u in 0..3 {
                        app.p.done[u] = 5;
                    }
                }
                "profile" => app.tab = Tab::Profile,
                // the learning path with a little progress, for store pictures
                "learn-demo" => {
                    app.p = Progress { gender: app.p.gender, theme: app.p.theme, ..Progress::default() };
                    app.p.fix();
                    app.p.done[0] = 5;
                    app.p.done[1] = 2;
                    app.p.streak = 4;
                    app.p.best_streak = 4;
                    app.p.last_day = today();
                    app.p.xp_total = 180;
                    app.p.xp_by_day.insert(today(), 15);
                    app.p.lessons_done = 7;
                    app.p.lesson_day = today();
                }
                // the purchase offer on the path (units 1-2 done), to check the Google Play build's screens
                "paywall-demo" => {
                    app.p.done[0] = 5;
                    app.p.done[1] = 5;
                    app.p.last_day = today();
                    app.paywall_demo = true;
                    app.show_paywall = true;
                    app.buy_state = 1;
                    app.buy_price = "₩9,900".to_string();
                }
                "confusables-list" => {
                    app.tab = Tab::Words;
                    app.words_mode = 2;
                }
                "words-star" | "phrasebook" => {
                    app.tab = Tab::Words;
                    for u in 0..4 {
                        app.p.done[u] = 5;
                    }
                    if o == "phrasebook" {
                        app.words_mode = 1;
                    } else {
                        app.word_filter = 1;
                        for k in ["0-1", "0-4", "1-2", "2-7", "3-0"] {
                            app.p.starred.push(k.to_string());
                        }
                    }
                }
                "profile-demo" => {
                    app.tab = Tab::Profile;
                    for u in 0..5 {
                        app.p.done[u] = 5;
                    }
                    app.p.done[5] = 2;
                    let t = today();
                    for (k, xp) in [(0, 25), (1, 10), (2, 30), (4, 20), (5, 15), (8, 40), (9, 20), (12, 5)] {
                        app.p.xp_by_day.insert(t - k, xp);
                    }
                    for u in 0..5 {
                        for i in 0..15 {
                            let level = ((u * 7 + i * 3) % 6) as u8 / if u > 2 { 2 } else { 1 };
                            app.p.stats.insert(wkey(u, i), WordStat { level, due: t + 1, right: 3, wrong: 1 });
                        }
                    }
                    for (name, r, w) in [("평성", 9, 1), ("저성", 6, 3), ("하강", 4, 5), ("고성", 7, 2), ("상승", 5, 2)] {
                        app.p.tone_stats.insert(name.to_string(), (r, w));
                    }
                }
                "placement-result" => {
                    app.placement = Some([4, 3, 1]);
                }
                "tips" => {
                    app.p.done[0] = 5;
                    app.p.done[1] = 5;
                    app.tip_unit = Some((16, true));
                }
                "notebook" => {
                    app.tab = Tab::Practice;
                    app.p.done[0] = 2;
                    for (u, i, sen) in [(0usize, 6usize, false), (0, 3, true), (0, 1, false), (0, 8, false)] {
                        app.p.note_wrong(u, i, sen);
                    }
                    app.p.note_wrong(0, 6, false);
                    app.p.note_right(0, 1, false);
                }
                // test pictures of the alphabet quizzes: "q-<kind>" or "q-<kind>@<question number>"
                q if q.starts_with("q-") => {
                    let (name, at) = match q[2..].split_once('@') {
                        Some((n, i)) => (n, i.parse::<usize>().unwrap_or(0)),
                        None => (&q[2..], 0),
                    };
                    let kind = match name {
                        "letters" => Some(LessonKind::Letters),
                        "vowels" => Some(LessonKind::Vowels),
                        "spelling" => Some(LessonKind::Spelling),
                        "class" => Some(LessonKind::ConsonantClass),
                        "tonerules" => Some(LessonKind::ToneRules),
                        "finals" => Some(LessonKind::Finals),
                        "reading" => Some(LessonKind::Reading),
                        "sentence" => Some(LessonKind::SentenceReading),
                        "signs" => Some(LessonKind::Signs),
                        "digits" => Some(LessonKind::Digits),
                        "toneear" => Some(LessonKind::ToneEar),
                        "prices" => Some(LessonKind::Prices),
                        "times" => Some(LessonKind::Times),
                        "dates" => Some(LessonKind::Dates),
                        "confusables" => Some(LessonKind::Confusables),
                        "scene" => Some(LessonKind::Scene { n: 0 }),
                        "placement" => Some(LessonKind::Placement),
                        "practice" => Some(LessonKind::Practice),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        for u in 0..UNITS.len() {
                            app.p.done[u] = 5;
                        }
                        app.start(kind, 0.0);
                        if let Some(run) = app.run.as_mut() {
                            run.pos = at.min(run.queue.len().saturating_sub(1));
                        }
                    }
                }
                "scenes" => {
                    for u in 0..3 {
                        app.p.done[u] = 5;
                    }
                    app.tab = Tab::Practice;
                }
                "dialogue" => {
                    for u in 0..3 {
                        app.p.done[u] = 5;
                    }
                    app.start(LessonKind::Dialogue, 0.0);
                }
                "lesson" | "tiles" | "match" | "feedback" | "tone" | "flash" | "flash-back" | "spell" | "fill" | "shadow" | "wrong" | "dictation" => {
                    let lesson = match o {
                        "shadow" => 1,
                        "dictation" => 3,
                        _ => 0,
                    };
                    app.start(if o == "fill" { LessonKind::Normal { unit: 1, lesson: 2 } } else { LessonKind::Normal { unit: 0, lesson } }, 0.0);
                    if let Some(run) = app.run.as_mut() {
                        let want = match o {
                            "tiles" => 13,
                            "match" => 11,
                            "tone" => 9,
                            "feedback" | "wrong" => 5,
                            "spell" => 10,
                            "fill" => 5,
                            "shadow" => 13,
                            "dictation" => 10,
                            _ => 0,
                        };
                        run.pos = want.min(run.queue.len() - 1);
                        if o == "flash-back" {
                            run.st.flipped = true;
                        }
                        if o == "spell" {
                            run.st.placed = vec![0];
                        }
                        if o == "tiles" {
                            run.st.placed = vec![0, 1];
                        }
                        if o == "wrong" {
                            run.st.selected = Some(0);
                            run.feedback = Some(false);
                            run.note = None;
                        }
                        if o == "feedback" {
                            run.st.selected = Some(0);
                            run.feedback = Some(matches!(run.ex().body, Body::Choice { correct: 0, .. }));
                        }
                    }
                }
                "summary" => {
                    app.summary = Some(Summary {
                        xp: 15,
                        accuracy: 80,
                        secs: 154,
                        practice: false,
                        review: false,
                        streak_up: Some(1),
                        unit_finished: None,
                        missed: vec!["ขอโทษ = 죄송합니다".into(), "สวัสดีครับ (싸왓디 크랍)".into()],
                        mistake_review: false,
                        graduated: 0,
                    })
                }
                _ => {}
            }
        }
        if !app.demo && app.shot.is_none() {
            app.push_widget();
        }
        if app.shot.is_none() && app.p.reminder_on {
            // Opening the app re-books the next 7 days (and skips today if already studied).
            app.sync_reminder();
        }
        app
    }

    /// Units after the free ones stay closed in the Google Play build until the full unlock is bought.
    fn paywall_locks(&self, unit: usize) -> bool {
        notify::paywall_enabled() && (!self.demo || self.paywall_demo) && !self.owned && unit >= FREE_UNITS
    }

    /// Asks the Java side about the purchase twice a second (cheap) and shows its messages.
    fn poll_billing(&mut self, ctx: &egui::Context, now: f64) {
        self.p.locked_from = if notify::paywall_enabled() && !self.owned && (!self.demo || self.paywall_demo) { Some(FREE_UNITS) } else { None };
        if !notify::paywall_enabled() || self.paywall_demo || now - self.buy_poll < 0.5 {
            return;
        }
        self.buy_poll = now;
        self.buy_state = notify::billing_state();
        self.owned = self.buy_state == 2;
        if self.buy_price.is_empty() {
            self.buy_price = notify::billing_price();
        }
        let m = notify::billing_message();
        if !m.is_empty() {
            self.toast(&m, now);
            self.show_paywall = false;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }

    /// The window that offers the full unlock.
    fn paywall_window(&mut self, ctx: &egui::Context, now: f64) {
        if !self.show_paywall || self.owned {
            return;
        }
        let mut close = false;
        egui::Window::new("paywall")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(ctx.content_rect().width().min(380.0) - 24.0, 0.0))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("전체 단원 열기").font(bold(22.0)));
                });
                ui.add_space(6.0);
                ui.label(RichText::new(format!("단원 1~{}은 무료예요. 한 번만 결제하면 나머지 {}개 단원이 모두 열려요. 구독이 아니에요.", FREE_UNITS, UNITS.len() - FREE_UNITS)).font(font(15.0)));
                ui.add_space(4.0);
                ui.label(RichText::new("같은 구글 계정이면 앱을 다시 설치하거나 새 폰에서도 '구매 복원'으로 다시 열 수 있어요.").font(font(14.0)).color(muted()));
                ui.add_space(10.0);
                let label = match (self.buy_state, self.buy_price.is_empty()) {
                    (3, _) => "결제 처리 중이에요".to_string(),
                    (1, false) => format!("{} 결제하고 열기", self.buy_price),
                    _ => "결제 정보를 불러오는 중…".to_string(),
                };
                if button3d(ui, &label, vec2(ui.available_width(), 52.0), PRIMARY, self.buy_state == 1).clicked() {
                    notify::billing_buy();
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if outline_button(ui, "구매 복원", vec2(140.0, 44.0), fg()).clicked() {
                        notify::billing_refresh();
                        self.toast("구글 플레이에서 구매 내역을 확인하고 있어요", now);
                    }
                    if outline_button(ui, "닫기", vec2(100.0, 44.0), fg()).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.show_paywall = false;
        }
    }

    fn toast(&mut self, text: &str, now: f64) {
        self.toast = Some((text.to_string(), now));
    }

    fn build(&mut self, kind: LessonKind) -> Vec<Exercise> {
        let focus = match (kind, self.practice_focus.take()) {
            (LessonKind::Practice, Some(f)) if !f.is_empty() => f,
            _ => self.p.review_order(),
        };
        let mistakes = self.p.notebook_order();
        let due_s = if kind == LessonKind::Practice { self.p.due_sentences() } else { Vec::new() };
        // locked units count as not reached (dialogues and practice only use what is open)
        let done: Vec<u8> = self.p.done.iter().enumerate().map(|(u, d)| if self.p.locked_from.map(|l| u >= l).unwrap_or(false) { 0 } else { *d }).collect();
        let ctx = lesson::Ctx { tts: self.audio.available(), female: self.p.female(), focus: &focus, mistakes: &mistakes, done: &done, sentences: &due_s };
        lesson::build(kind, &mut self.rng, &ctx)
    }

    fn start(&mut self, kind: LessonKind, now: f64) {
        let ex = self.build(kind);
        let n = ex.len();
        self.run = Some(Run {
            kind,
            queue: ex.into_iter().map(|e| (e, false)).collect(),
            pos: 0,
            first_total: n,
            first_right: 0,
            mistakes: 0,
            combo: 0,
            st: ExState::default(),
            feedback: None,
            started: now,
            missed: Vec::new(),
            graduated: 0,
            confirm_quit: false,
            note: None,
            results: Vec::new(),
        });
        self.summary = None;
        self.rest_used = false;
    }

    fn try_start(&mut self, unit: usize, lesson: usize, now: f64) {
        // the unit's tip card comes first, once, before its first lesson
        if lesson == 0 && !self.demo && !self.p.tips_seen.contains(&unit) && !crate::tips::of(unit).is_empty() {
            self.tip_unit = Some((unit, true));
            return;
        }
        self.start(LessonKind::Normal { unit, lesson }, now);
    }

    /// Placement test result: right answers per level and the suggested start.
    fn placement_window(&mut self, ctx: &egui::Context) {
        let Some(score) = self.placement else { return };
        let levels = crate::data::LEVELS;
        // pass a level (3 of 4 right) to skip it
        let rec = if score[0] >= 3 && score[1] >= 3 { 2 } else if score[0] >= 3 { 1 } else { 0 };
        let mut close = false;
        egui::Window::new("placement")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(ctx.content_rect().width().min(420.0) - 24.0, 0.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("실력 테스트 결과").font(bold(22.0)));
                ui.add_space(8.0);
                for (k, lv) in levels.iter().enumerate().take(3) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(lv.1).font(bold(15.0)));
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 48.0, 10.0), Sense::hover());
                        progress_bar(ui.painter(), r, score[k] as f32 / 4.0, if score[k] >= 3 { GREEN } else { PRIMARY });
                        ui.label(RichText::new(format!("{}/4", score[k])).font(font(14.0)).color(muted()));
                    });
                }
                ui.add_space(8.0);
                let (start, name) = (levels[rec].0, levels[rec].1);
                let msg = if rec == 0 {
                    "기초부터 차근차근 시작하는 걸 추천해요".to_string()
                } else {
                    format!("{} 과정(단원 {})부터 시작하는 걸 추천해요. 앞 단원은 끝낸 것으로 해요", name, start + 1)
                };
                ui.add(egui::Label::new(RichText::new(msg).font(font(15.0))).wrap());
                ui.add_space(10.0);
                let w = ui.available_width();
                if button3d(ui, if rec == 0 { "기초부터 시작" } else { "추천대로 시작" }, vec2(w, 48.0), PRIMARY, true).clicked() {
                    self.p.skip_to(start);
                    self.scroll_to_current = true;
                    self.save_now = true;
                    close = true;
                }
                if rec > 0 && outline_button(ui, "처음부터 할게요", vec2(w, 46.0), fg()).clicked() {
                    self.scroll_to_current = true;
                    close = true;
                }
            });
        if close {
            self.placement = None;
        }
    }

    /// The tip card of a unit: a few grammar and usage points, before the first lesson or from the banner.
    fn tip_window(&mut self, ctx: &egui::Context, now: f64) {
        let Some((u, then_start)) = self.tip_unit else { return };
        let mut close = false;
        let mut go = false;
        egui::Window::new("unit_tip")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(ctx.content_rect().width().min(440.0) - 24.0, 0.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("단원 {} · {}", u + 1, UNITS[u].title)).font(font(14.0)).color(muted()));
                ui.label(RichText::new("이 단원의 요점").font(bold(22.0)));
                ui.add_space(8.0);
                for tip in crate::tips::of(u) {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 22.0), Sense::hover());
                        ui.painter().circle_filled(Pos2::new(r.center().x, r.top() + 11.0), 3.0, PRIMARY);
                        ui.add(egui::Label::new(RichText::new(*tip).font(font(15.0))).wrap());
                    });
                    ui.add_space(6.0);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let w = ui.available_width();
                    if then_start {
                        if button3d(ui, "레슨 시작", vec2((w - 8.0) * 0.6, 48.0), PRIMARY, true).clicked() {
                            go = true;
                        }
                        if outline_button(ui, "닫기", vec2((w - 8.0) * 0.4, 48.0), fg()).clicked() {
                            close = true;
                        }
                    } else if button3d(ui, "확인", vec2(w, 48.0), PRIMARY, true).clicked() {
                        close = true;
                    }
                });
            });
        if go || close {
            self.tip_unit = None;
            if then_start && !self.p.tips_seen.contains(&u) {
                self.p.tips_seen.push(u);
            }
        }
        if go {
            self.start(LessonKind::Normal { unit: u, lesson: 0 }, now);
        }
    }

    fn finish(&mut self, run: Run, now: f64) {
        self.save_now = true;
        if run.kind == LessonKind::Placement {
            let mut score = [0usize; 3];
            for (k, ok) in run.results.iter().enumerate() {
                if *ok {
                    score[(k / 4).min(2)] += 1;
                }
            }
            self.placement = Some(score);
            self.tab = Tab::Learn;
            return;
        }
        let t = today();
        let (xp, practice, review) = match run.kind {
            LessonKind::Practice | LessonKind::Mistakes | LessonKind::Letters | LessonKind::Vowels | LessonKind::Spelling | LessonKind::ConsonantClass | LessonKind::ToneRules | LessonKind::Finals | LessonKind::Reading | LessonKind::SentenceReading | LessonKind::Signs | LessonKind::Digits | LessonKind::ToneEar | LessonKind::Prices | LessonKind::Times | LessonKind::Dates | LessonKind::Confusables | LessonKind::Dialogue | LessonKind::Scene { .. } | LessonKind::Placement => (5 + run.first_right.min(5) as u32, true, false),
            LessonKind::Normal { lesson, .. } => {
                let base = if lesson == LESSONS_PER_UNIT - 1 { 20 } else { 10 };
                (base + if run.mistakes == 0 { 5 } else { 0 }, false, lesson == LESSONS_PER_UNIT - 1)
            }
        };
        match run.kind {
            LessonKind::Normal { .. } => self.p.lesson_day = t,
            LessonKind::Practice => {}
            _ => self.p.extra_day = t,
        }
        let mut unit_finished = None;
        if let LessonKind::Normal { unit, lesson } = run.kind {
            if lesson == self.p.done[unit] as usize {
                self.p.done[unit] += 1;
                if self.p.done[unit] as usize == LESSONS_PER_UNIT {
                    unit_finished = Some(unit);
                }
            }
        }
        let streak_up = if self.p.last_day == t {
            None
        } else {
            self.p.streak = if self.p.last_day == t - 1 {
                self.p.streak + 1
            } else if self.p.last_day == t - 2 && self.p.rest_ok(t - 1) && self.p.streak > 0 {
                // missed yesterday only: this week's rest day keeps the streak
                self.p.rest_week = (t - 1).div_euclid(7);
                self.rest_used = true;
                self.p.streak + 1
            } else {
                1
            };
            self.p.last_day = t;
            self.p.best_streak = self.p.best_streak.max(self.p.streak);
            Some(self.p.streak)
        };
        if self.p.reminder_on {
            // Studied today: move today's reminder out of the way, and refresh the counts in the messages.
            self.sync_reminder();
        }
        self.p.xp_total += xp;
        *self.p.xp_by_day.entry(t).or_insert(0) += xp;
        self.p.lessons_done += 1;
        if run.mistakes == 0 && !practice {
            self.p.perfect_lessons += 1;
        }
        let accuracy = if run.first_total == 0 { 100 } else { (run.first_right * 100 / run.first_total) as u32 };
        self.summary = Some(Summary {
            xp,
            accuracy,
            secs: (now - run.started).max(0.0) as u32,
            practice,
            review,
            streak_up,
            unit_finished,
            missed: run.missed.clone(),
            mistake_review: run.kind == LessonKind::Mistakes,
            graduated: run.graduated,
        });
        self.audio.effect(true);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // A phone may close the app right after a lesson: write the record at once instead of waiting
        // for the next automatic save.
        if self.save_now {
            self.save_now = false;
            self.push_widget();
            if let Some(storage) = frame.storage_mut() {
                self.save(storage);
                storage.flush();
            }
        }
        let now = ctx.input(|i| i.time);
        // light / dark
        let want_dark = match self.p.theme {
            1 => false,
            2 => true,
            _ => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        if want_dark != is_dark() || !self.theme_applied {
            apply_theme(&ctx, want_dark);
            self.theme_applied = true;
        }
        self.handle_shot(&ctx);
        self.poll_billing(&ctx, now);
        // Make sure the window really is the portrait (phone) size at the start.
        self.frames += 1;
        if self.frames <= 3 {
            log::info!("frame {} size {:?}", self.frames, ctx.content_rect());
        }
        if self.frames == 2 {
            let args: Vec<String> = std::env::args().collect();
            let size = args
                .iter()
                .position(|a| a == "--size")
                .and_then(|i| args.get(i + 1))
                .and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some(vec2(w.parse().ok()?, h.parse().ok()?))
                })
                .unwrap_or(vec2(430.0, 880.0));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }

        // Phones: keep clear of the status bar (top) and the gesture bar (bottom).
        #[cfg(target_os = "android")]
        {
            let band = if self.splash || !is_dark() { Color32::from_rgb(38, 34, 112) } else { bg() };
            egui::Panel::top("android_top").exact_size(38.0).show_separator_line(false).frame(egui::Frame::NONE.fill(band)).show(ui, |_| {});
            egui::Panel::bottom("android_bottom").exact_size(16.0).show_separator_line(false).frame(egui::Frame::NONE.fill(band)).show(ui, |_| {});
        }
        // iPhone: keep clear of the notch / Dynamic Island (top) and the home bar (bottom).
        #[cfg(target_os = "ios")]
        {
            let (top, bottom) = crate::safe_insets();
            let band = if self.splash { Color32::from_rgb(38, 34, 112) } else { bg() };
            egui::Panel::top("ios_top").exact_size(top).show_separator_line(false).frame(egui::Frame::NONE.fill(band)).show(ui, |_| {});
            egui::Panel::bottom("ios_bottom").exact_size(bottom).show_separator_line(false).frame(egui::Frame::NONE.fill(if self.splash { Color32::from_rgb(38, 34, 112) } else { bg() })).show(ui, |_| {});
        }
        // follow the phone's text size setting by enlarging the whole picture (capped, so layouts still fit)
        {
            let t = ui.input(|i| i.time);
            if t - self.scale_polled > 1.5 {
                self.scale_polled = t;
                // never make the picture so large that the screen is narrower than ~335 dp (the card layouts stay clean down to there)
                let width_now = ui.ctx().content_rect().width() * ui.ctx().zoom_factor();
                let cap = (width_now / 335.0).clamp(1.0, 1.3);
                let want = notify::font_scale().clamp(1.0, cap);
                if (want - self.zoom).abs() > 0.01 && self.shot.is_none() {
                    self.zoom = want;
                    ui.ctx().set_zoom_factor(want);
                }
            }
        }
        // the Back button / gesture (Android): step back one level, and exit from the first screen
        let t_now = ui.input(|i| i.time);
        if t_now - self.back_polled > 0.06 {
            self.back_polled = t_now;
            if notify::back_pressed() {
                if let Some(run) = self.run.as_mut() {
                    run.confirm_quit = !run.confirm_quit;
                } else if self.summary.is_some() {
                    self.summary = None;
                } else if self.splash || self.p.gender == 0 {
                    notify::exit_app();
                } else if self.tab != Tab::Learn {
                    self.tab = Tab::Learn;
                } else {
                    notify::exit_app();
                }
            }
        }
        // never keep the microphone open when the app goes to the background
        if matches!(self.rec, RecUi::Recording(_)) && !ui.ctx().input(|i| i.focused) {
            notify::rec_clear();
            self.rec = RecUi::Idle;
            self.rec_key = usize::MAX;
        }
        // the learner's own recording is thrown away as soon as the lesson is left
        if self.run.is_none() && self.rec != RecUi::Idle {
            notify::rec_clear();
            self.rec = RecUi::Idle;
            self.rec_key = usize::MAX;
        }
        if self.icon_mode {
            egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(Color32::from_rgb(20, 170, 150))).show(ui, |ui| {
                let r = ui.max_rect();
                let p = ui.painter();
                let c = r.center();
                p.circle_filled(c + vec2(0.0, r.width() * 0.62), r.width() * 0.5, Color32::from_rgb(14, 130, 115));
                paint_mascot(p, c + vec2(0.0, -r.width() * 0.04), r.width() * 0.2, true);
            });
        } else if self.splash {
            self.splash_screen(ui, now);
        } else if self.p.gender == 0 {
            self.welcome_screen(ui);
        } else if self.run.is_some() {
            self.lesson_screen(ui, now);
        } else if self.summary.is_some() {
            self.summary_screen(ui, now);
        } else {
            self.main_screen(ui, now);
        }
        self.paint_toast(&ctx, now);
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // demo screens (test and store pictures) must never overwrite the learner's real record
        if self.shot.is_none() && !self.demo {
            self.p.muted = self.audio.muted;
            eframe::set_value(storage, STORE_KEY, &self.p);
        }
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(5)
    }

    fn persist_egui_memory(&self) -> bool {
        self.shot.is_none() && !self.demo
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        bg().to_normalized_gamma_f32()
    }
}

// ---------------------------------------------------------------- screenshot

impl App {
    fn handle_shot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else { return };
        shot.frames += 1;
        ctx.request_repaint();
        if shot.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if shot.frames >= 120 && (!shot.requested || shot.frames % 60 == 0) {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            let ctx2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for px in &img.pixels {
                    bytes.extend_from_slice(&px.to_srgba_unmultiplied());
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    match buf.save(&path) {
                        Ok(()) => eprintln!("screenshot saved to {}", path.display()),
                        Err(e) => eprintln!("screenshot failed: {e}"),
                    }
                }
                done.store(true, Ordering::SeqCst);
                ctx2.request_repaint();
            });
        }
        if shot.frames > 1200 {
            eprintln!("screenshot timed out");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn paint_toast(&mut self, ctx: &egui::Context, now: f64) {
        self.paywall_window(ctx, now);
        self.tip_window(ctx, now);
        self.placement_window(ctx);
        let Some((text, t0)) = self.toast.clone() else { return };
        let age = now - t0;
        if age > 3.0 {
            self.toast = None;
            return;
        }
        let alpha = ((3.0 - age).min(0.3) / 0.3) as f32;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toast")));
        let screen = ctx.content_rect();
        let g = p.layout_no_wrap(text, bold(15.0), WHITE);
        let size = g.size() + vec2(36.0, 22.0);
        let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.bottom() - 60.0), size);
        p.rect_filled(rect, CornerRadius::same(14), Color32::from_rgba_unmultiplied(50, 55, 65, (235.0 * alpha) as u8));
        p.galley(rect.center() - g.size() / 2.0, g, WHITE);
    }
}

// ---------------------------------------------------------------- main layout

impl App {
    /// Phone layout: a slim top bar with the stats and a tab bar at the bottom.
    fn mobile_bars(&mut self, ui: &mut Ui) {
        egui::Panel::top("m_top")
            .exact_size(52.0)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(surface()).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| {
                self.stat_row(ui);
            });
        egui::Panel::bottom("m_tabs")
            .exact_size(64.0)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(surface()))
            .show(ui, |ui| {
                let full = ui.max_rect();
                ui.painter().line_segment([full.left_top(), full.right_top()], Stroke::new(1.0, border()));
                let tabs = [(Tab::Learn, "학습"), (Tab::Letters, "알파벳"), (Tab::Words, "단어장"), (Tab::Practice, "연습"), (Tab::Profile, "내 정보")];
                let w = full.width() / tabs.len() as f32;
                for (k, (tab, label)) in tabs.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(full.left() + w * k as f32, full.top() + 2.0), vec2(w, full.height() - 2.0));
                    let resp = ui.interact(r, ui.scope_id().with(("mtab", k)), Sense::click());
                    let sel = self.tab == *tab;
                    let p = ui.painter();
                    let col = if sel { PRIMARY } else { muted() };
                    let ic = Pos2::new(r.center().x, r.top() + 20.0);
                    if sel {
                        p.rect_filled(Rect::from_center_size(ic, vec2(52.0, 30.0)), CornerRadius::same(15), primary_soft());
                    }
                    match tab {
                        Tab::Learn => paint_star(p, ic, 11.0, if sel { GOLD } else { col }),
                        Tab::Letters => {
                            p.text(ic, Align2::CENTER_CENTER, "ก", bold(20.0), col);
                        }
                        Tab::Words => {
                            p.text(ic, Align2::CENTER_CENTER, "가", bold(17.0), col);
                        }
                        Tab::Practice => paint_headphones(p, ic, 22.0, if sel { BLUE } else { col }),
                        Tab::Profile => {
                            p.circle_filled(ic + vec2(0.0, -4.0), 5.0, col);
                            p.circle_filled(ic + vec2(0.0, 9.0), 8.0, col);
                            p.rect_filled(Rect::from_min_size(ic + vec2(-10.0, 9.0), vec2(20.0, 10.0)), CornerRadius::ZERO, surface());
                        }
                    }
                    p.text(Pos2::new(r.center().x, r.bottom() - 12.0), Align2::CENTER_CENTER, *label, if sel { bold(12.0) } else { font(12.0) }, col);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.tab = *tab;
                    }
                }
            });
    }

    /// Compact home cards for the phone layout: daily goal, review, mistake notebook.
    /// "오늘 할 일": today's XP and up to three things to do, each ticked off when done.
    fn mobile_cards(&mut self, ui: &mut Ui, now: f64, w: f32) {
        let t = today();
        let xp = self.p.xp_today();
        let goal = self.p.daily_goal;
        let (due_w, due_s) = (self.p.due_count(), self.p.due_sentences().len());
        let learned = self.p.words_learned() > 0;
        let n_notes = self.p.notebook.len();
        // one recommended practice, changing day by day (the mistake notebook first when it has entries)
        let rec: (LessonKind, &str, String) = if n_notes > 0 {
            (LessonKind::Mistakes, "오답 노트", format!("틀린 문제 {}개 다시 풀기", n_notes))
        } else {
            let picks: [(LessonKind, &str, &str); 8] = [
                (LessonKind::ToneEar, "성조 듣기 훈련", "비슷하게 들리는 단어를 성조로 구별해요"),
                (LessonKind::Prices, "가격 듣기 훈련", "시장·택시에서 들리는 가격 알아듣기"),
                (LessonKind::Times, "시간 듣기 훈련", "บ่ายสองโมง, สองทุ่ม… 태국식 시간 알아듣기"),
                (LessonKind::Dates, "요일·날짜 듣기", "요일, 날짜, 전화번호 알아듣기"),
                (LessonKind::Confusables, "헷갈리는 말", "หนาว와 เย็น처럼 비슷한 말 구별하기"),
                (LessonKind::Dialogue, "대화 연습", "상대의 말에 알맞은 대답 고르기"),
                (LessonKind::Letters, "자음 이름 읽기", "태국 글자와 친해지기"),
                (LessonKind::Vowels, "모음 소리 맞추기", "모음이 내는 소리 익히기"),
            ];
            let mut usable: Vec<(LessonKind, &str, String)> = picks.iter().filter(|p| learned || p.0 != LessonKind::Dialogue).map(|p| (p.0, p.1, p.2.to_string())).collect();
            // a conversation scene, a different one each time it comes round
            let sn = (t / 5).rem_euclid(crate::data::SCENES.len() as i32) as usize;
            let scene = &crate::data::SCENES[sn];
            if !scene.turns.iter().any(|x| self.paywall_locks((x.1).0)) {
                usable.push((LessonKind::Scene { n: sn }, "대화 장면", format!("{} · 내 차례마다 알맞은 말 고르기", scene.title)));
            }
            usable.swap_remove((t.rem_euclid(usable.len() as i32)) as usize)
        };
        let mut action: Option<u8> = None;
        card_frame().inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
            ui.set_width(w - 32.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                paint_bolt(ui.painter(), r.center(), 24.0, GOLD);
                ui.label(RichText::new("오늘 할 일").font(bold(17.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("XP {} / {}", xp.min(goal), goal)).font(font(14.0)).color(muted()));
                });
            });
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
            progress_bar(ui.painter(), r, xp as f32 / goal as f32, GOLD);
            ui.add_space(6.0);
            let lesson_sub = match self.p.current() {
                Some((u, l)) => format!("단원 {} · {} · 레슨 {}", u + 1, UNITS[u].title, l + 1),
                None => "모든 단원을 끝냈어요".to_string(),
            };
            if Self::todo_row(ui, self.p.lesson_day == t, "레슨 하나 하기", &lesson_sub, true) {
                action = Some(0);
            }
            if learned {
                let sub = match (due_w, due_s) {
                    (0, 0) => "오늘 복습을 다 끝냈어요".to_string(),
                    (a, 0) => format!("다시 볼 때가 된 단어 {}개", a),
                    (a, b) => format!("단어 {}개 · 문장 {}개", a, b),
                };
                if Self::todo_row(ui, due_w + due_s == 0, "오늘의 복습", &sub, true) {
                    action = Some(1);
                }
            }
            let rec_done = rec.0 != LessonKind::Mistakes && self.p.extra_day == t;
            if Self::todo_row(ui, rec_done, rec.1, &rec.2, false) {
                action = Some(2);
            }
        });
        match action {
            Some(0) => {
                if let Some((u, l)) = self.p.current() {
                    if self.paywall_locks(u) {
                        self.show_paywall = true;
                    } else {
                        self.try_start(u, l, now);
                    }
                }
            }
            Some(1) => self.start(LessonKind::Practice, now),
            Some(2) => self.start(rec.0, now),
            _ => {}
        }
        ui.add_space(4.0);
    }

    /// One row of "오늘 할 일": a tick circle, a title, a short line, and a chevron. Returns true when tapped.
    fn todo_row(ui: &mut Ui, done: bool, title: &str, sub: &str, line_above: bool) -> bool {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(10), hover());
        }
        let _ = line_above;
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, border()));
        let c = Pos2::new(rect.left() + 14.0, rect.center().y);
        if done {
            p.circle_filled(c, 11.0, GREEN);
            paint_check(p, c, 12.0, WHITE, 3.0);
        } else {
            p.circle_stroke(c, 10.0, Stroke::new(2.0, border()));
        }
        let x = rect.left() + 36.0;
        p.text(Pos2::new(x, rect.center().y - 10.0), Align2::LEFT_CENTER, title, bold(15.0), if done { muted() } else { fg() });
        let g = p.layout_no_wrap(sub.to_string(), font(13.0), muted());
        let max_w = rect.right() - 28.0 - x;
        if g.size().x <= max_w {
            p.galley(Pos2::new(x, rect.center().y + 3.0), g, muted());
        } else {
            let g = p.layout(sub.to_string(), font(12.0), muted(), max_w);
            p.galley(Pos2::new(x, rect.center().y + 2.0), g, muted());
        }
        // chevron
        let cx = rect.right() - 12.0;
        let cy = rect.center().y;
        p.line_segment([Pos2::new(cx - 4.0, cy - 6.0), Pos2::new(cx + 2.0, cy)], Stroke::new(2.0, faint()));
        p.line_segment([Pos2::new(cx + 2.0, cy), Pos2::new(cx - 4.0, cy + 6.0)], Stroke::new(2.0, faint()));
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// The cover screen.
    fn splash_screen(&mut self, ui: &mut Ui, now: f64) {
        let t0 = *self.splash_t0.get_or_insert(now);
        let t = (now - t0) as f32;
        let mut go = false;
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(Color32::from_rgb(38, 34, 112))).show(ui, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let p = &p;
            // floating Thai letters
            for (k, ch) in ["ก", "ข", "ส", "ม", "ว", "ด", "น", "ร"].iter().enumerate() {
                let fx = (k as f32 * 0.137 + 0.08) % 1.0;
                let bob = (t * 0.8 + k as f32 * 1.3).sin() * 10.0;
                let y = r.top() + r.height() * (0.1 + 0.8 * ((k * 5 % 8) as f32 / 8.0)) + bob;
                p.text(Pos2::new(r.left() + r.width() * fx, y), Align2::CENTER_CENTER, *ch, bold(46.0), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
            }
            let cx = r.center().x;
            let mut y = r.top() + r.height() * 0.5 - 190.0;
            if y < r.top() + 10.0 {
                y = r.top() + 10.0;
            }
            let bounce = (t * 2.2).sin() * 5.0;
            paint_mascot(p, Pos2::new(cx, y + 90.0 + bounce), 70.0, true);
            p.text(Pos2::new(cx, y + 215.0), Align2::CENTER_CENTER, "สวัสดี", bold(44.0), Color32::from_rgb(255, 224, 130));
            p.text(Pos2::new(cx, y + 268.0), Align2::CENTER_CENTER, "사왓디", bold(54.0), WHITE);
            p.text(Pos2::new(cx, y + 314.0), Align2::CENTER_CENTER, "한국인을 위한 태국어", font(17.0), Color32::from_white_alpha(220));
            let bw = 320.0f32.min(r.width() - 60.0);
            let btn = Rect::from_center_size(Pos2::new(cx, y + 392.0), vec2(bw, 56.0));
            let mut ui_btn = ui.new_child(egui::UiBuilder::new().max_rect(btn));
            if button3d(&mut ui_btn, "시작하기", vec2(bw, 56.0), Color32::from_rgb(255, 170, 40), true).clicked() {
                go = true;
            }
            p.text(Pos2::new(cx, y + 452.0), Align2::CENTER_CENTER, "화면을 눌러도 시작돼요", font(14.0), Color32::from_white_alpha(170));
            p.text(Pos2::new(cx, r.bottom() - 46.0), Align2::CENTER_CENTER, format!("버전 {}", APP_VERSION), font(14.0), Color32::from_white_alpha(150));
        });
        if go || (t > 0.4 && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) || i.pointer.any_click())) {
            self.splash = false;
        }
    }

    fn main_screen(&mut self, ui: &mut Ui, now: f64) {
        let width = ui.available_width();
        let narrow = width < 760.0 || self.force_narrow;
        if narrow {
            self.mobile_bars(ui);
        } else {
            egui::Panel::left("nav")
                .exact_size(220.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(surface()).inner_margin(Margin::symmetric(16, 22)))
                .show(ui, |ui| self.nav(ui));
        }
        if width > 1050.0 {
            egui::Panel::right("side")
                .exact_size(330.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(bg()).inner_margin(Margin { left: 8, right: 24, top: 22, bottom: 16 }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.side(ui, now));
                });
        }
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| {
            // line between nav and content
            let r = ui.max_rect();
            if !narrow {
                ui.painter().line_segment([r.left_top(), r.left_bottom()], Stroke::new(2.0, border()));
            }
            match self.tab {
                Tab::Learn => self.learn_tab(ui, now),
                Tab::Letters => self.letters_tab(ui),
                Tab::Words => self.words_tab(ui, now),
                Tab::Practice => self.practice_tab(ui, now),
                Tab::Profile => self.profile_tab(ui, now),
            }
        });
    }

    fn nav(&mut self, ui: &mut Ui) {
        // logo
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        let p = ui.painter();
        paint_mascot(p, Pos2::new(rect.left() + 28.0, rect.center().y - 4.0), 20.0, true);
        p.text(Pos2::new(rect.left() + 62.0, rect.center().y - 12.0), Align2::LEFT_CENTER, "사왓디", bold(28.0), PRIMARY);
        p.text(Pos2::new(rect.left() + 63.0, rect.center().y + 15.0), Align2::LEFT_CENTER, "한국인을 위한 태국어", font(12.0), muted());
        ui.add_space(18.0);
        let items = [(Tab::Learn, "학습"), (Tab::Letters, "알파벳 학습"), (Tab::Words, "단어장"), (Tab::Practice, "연습"), (Tab::Profile, "프로필")];
        for (tab, label) in items {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            let sel = self.tab == tab;
            let p = ui.painter();
            if sel {
                p.rect_filled(rect, CornerRadius::same(12), primary_soft());
                p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(2.0, lighten(PRIMARY, 0.45)), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(12), hover());
            }
            let ic = Pos2::new(rect.left() + 28.0, rect.center().y);
            let col = if sel { PRIMARY } else { Color32::from_rgb(120, 125, 135) };
            match tab {
                Tab::Learn => paint_star(p, ic, 13.0, if sel { GOLD } else { col }),
                Tab::Letters => {
                    p.text(ic, Align2::CENTER_CENTER, "ก", bold(22.0), if sel { ORANGE } else { col });
                }
                Tab::Words => {
                    let b = Rect::from_center_size(ic, vec2(22.0, 26.0));
                    p.rect_filled(b, CornerRadius::same(4), if sel { BLUE } else { col });
                    p.text(b.center(), Align2::CENTER_CENTER, "가", bold(12.0), WHITE);
                }
                Tab::Practice => paint_headphones(p, ic, 26.0, if sel { BLUE } else { col }),
                Tab::Profile => {
                    let c = if sel { Color32::from_rgb(140, 100, 230) } else { col };
                    p.circle_filled(ic + vec2(0.0, -6.0), 6.5, c);
                    p.circle_filled(ic + vec2(0.0, 11.0), 11.0, c);
                    p.rect_filled(Rect::from_min_size(ic + vec2(-13.0, 12.0), vec2(26.0, 12.0)), CornerRadius::ZERO, surface());
                    if sel {
                        p.rect_filled(Rect::from_min_size(ic + vec2(-13.0, 12.0), vec2(26.0, 12.0)), CornerRadius::ZERO, primary_soft());
                    } else if resp.hovered() {
                        p.rect_filled(Rect::from_min_size(ic + vec2(-13.0, 12.0), vec2(26.0, 12.0)), CornerRadius::ZERO, hover());
                    }
                }
            }
            p.text(Pos2::new(rect.left() + 56.0, rect.center().y), Align2::LEFT_CENTER, label, bold(15.0), if sel { PRIMARY } else { fg() });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.tab = tab;
            }
            ui.add_space(4.0);
        }
        // bottom: sound toggle
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            // order is bottom-up: quit, sound, then the theme switch above them
            {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(10), hover());
                }
                let c = Pos2::new(rect.left() + 26.0, rect.center().y);
                p.circle_stroke(c, 8.0, Stroke::new(2.5, RED));
                p.line_segment([c + vec2(0.0, -12.0), c + vec2(0.0, -2.0)], Stroke::new(2.5, surface()));
                p.line_segment([c + vec2(0.0, -11.0), c + vec2(0.0, -1.0)], Stroke::new(2.5, RED));
                p.text(Pos2::new(rect.left() + 50.0, rect.center().y), Align2::LEFT_CENTER, "앱 종료", font(14.0), muted());
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.tab = Tab::Profile;
                    self.confirm_exit = true;
                }
            }
            self.sound_row(ui);
            let dark = is_dark();
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(10), hover());
            }
            let c = Pos2::new(rect.left() + 26.0, rect.center().y);
            if dark {
                p.circle_filled(c, 9.0, GOLD);
                p.circle_filled(c + vec2(5.0, -4.0), 8.0, if resp.hovered() { hover() } else { surface() });
            } else {
                p.circle_filled(c, 6.0, ORANGE);
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    let d = vec2(a.cos(), a.sin());
                    p.line_segment([c + d * 8.5, c + d * 11.5], Stroke::new(2.0, ORANGE));
                }
            }
            let label = if dark { "다크 모드" } else { "라이트 모드" };
            p.text(Pos2::new(rect.left() + 50.0, rect.center().y), Align2::LEFT_CENTER, label, font(14.0), muted());
            if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("눌러서 화면 밝기를 바꿔요").clicked() {
                self.p.theme = if dark { 1 } else { 2 };
            }
        });
    }

    fn sound_row(&mut self, ui: &mut Ui) {
        {
            let label = if self.audio.muted { "소리 꺼짐" } else { "소리 켜짐" };
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(10), hover());
            }
            let c = if self.audio.muted { muted() } else { BLUE };
            paint_speaker(p, Pos2::new(rect.left() + 26.0, rect.center().y), 20.0, c);
            if self.audio.muted {
                p.line_segment([Pos2::new(rect.left() + 16.0, rect.center().y - 10.0), Pos2::new(rect.left() + 36.0, rect.center().y + 10.0)], Stroke::new(2.5, RED));
            }
            p.text(Pos2::new(rect.left() + 50.0, rect.center().y), Align2::LEFT_CENTER, label, font(14.0), muted());
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.audio.muted = !self.audio.muted;
                self.p.muted = self.audio.muted;
            }
        }
    }

    fn stat_row(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let p = ui.painter();
        let y = rect.center().y;
        // wordmark: the little elephant and the app name
        paint_mascot(p, Pos2::new(rect.left() + 16.0, y + 1.0), 12.0, true);
        if rect.width() > 300.0 {
            p.text(Pos2::new(rect.left() + 36.0, y), Align2::LEFT_CENTER, "사왓디", bold(17.0), fg());
        }
        // stat chips, right-aligned: streak, XP, mistake notebook
        let streak_active = self.p.last_day == today();
        let n = self.p.notebook.len();
        let chips: [(u8, String, Color32, bool); 3] = [
            (0, self.p.streak_now().to_string(), ORANGE, streak_active),
            (1, self.p.xp_total.to_string(), GOLD, self.p.xp_total > 0),
            (2, n.to_string(), RED, n > 0),
        ];
        let mut x = rect.right() - 4.0;
        let mut note_rect = Rect::NOTHING;
        for (kind, text, color, on) in chips.iter().rev() {
            let g = p.layout_no_wrap(text.clone(), bold(14.0), if *on { ink(*color, 0.8) } else { muted() });
            let w = 34.0 + g.size().x + 12.0;
            let chip = Rect::from_min_max(Pos2::new(x - w, y - 15.0), Pos2::new(x, y + 15.0));
            p.rect_filled(chip, CornerRadius::same(15), if *on { lighten(*color, 0.86) } else { hover() });
            let ic = Pos2::new(chip.left() + 18.0, y);
            let icol = if *on { *color } else { faint() };
            match kind {
                0 => paint_flame(p, ic, 18.0, icol),
                1 => paint_bolt(p, ic, 18.0, icol),
                _ => paint_note(p, ic, 17.0, icol),
            }
            let tcol = if *on { ink(*color, 0.8) } else { muted() };
            p.galley(Pos2::new(chip.left() + 31.0, y - g.size().y / 2.0), g, tcol);
            if *kind == 2 {
                note_rect = chip;
            }
            x = chip.left() - 8.0;
        }
        let tip = ui.interact(note_rect, ui.scope_id().with("note_tip"), Sense::click());
        if tip.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("오답 노트: 틀린 문제 수 (눌러서 열기)").clicked() {
            self.tab = Tab::Practice;
        }
    }

    fn side(&mut self, ui: &mut Ui, now: f64) {
        self.stat_row(ui);
        ui.add_space(14.0);
        let w = ui.available_width();
        // daily goal
        card_frame().show(ui, |ui| {
            ui.set_width(w - 40.0);
            ui.label(RichText::new("오늘의 목표").font(bold(17.0)));
            ui.add_space(4.0);
            let xp = self.p.xp_today();
            let goal = self.p.daily_goal;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                paint_bolt(ui.painter(), r.center(), 40.0, GOLD);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("XP {} 얻기", goal)).font(bold(15.0)));
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                    progress_bar(ui.painter(), r, xp as f32 / goal as f32, GOLD);
                    ui.label(RichText::new(format!("{} / {} XP", xp.min(goal), goal)).font(font(14.0)).color(muted()));
                });
            });
        });
        ui.add_space(12.0);
        // hearts
        // review of weak words
        let (due_w, due_s) = (self.p.due_count(), self.p.due_sentences().len());
        let due = due_w + due_s;
        let learned = self.p.words_learned();
        if learned > 0 {
            card_frame().show(ui, |ui| {
                ui.set_width(w - 40.0);
                ui.label(RichText::new("복습하기").font(bold(17.0)));
                let msg = if due_s > 0 {
                    format!("다시 볼 때가 된 단어 {}개, 문장 {}개가 있어요", due_w, due_s)
                } else if due > 0 {
                    format!("다시 볼 때가 된 단어가 {}개 있어요", due)
                } else {
                    "오늘 복습할 단어를 모두 끝냈어요".to_string()
                };
                ui.label(RichText::new(msg).font(font(14.0)).color(muted()));
                ui.add_space(4.0);
                let label = if due > 0 { "오늘의 복습 시작" } else { "그래도 연습하기" };
                if button3d(ui, label, vec2(ui.available_width(), 44.0), BLUE, true).clicked() {
                    self.start(LessonKind::Practice, now);
                }
            });
            ui.add_space(12.0);
        }
        // conversation practice: scenes and short dialogues
        {
            card_frame().show(ui, |ui| {
                ui.set_width(w - 40.0);
                ui.label(RichText::new("대화 연습").font(bold(17.0)));
                ui.label(RichText::new(format!("식당·택시·호텔 같은 상황 대화 {}개", crate::data::SCENES.len())).font(font(14.0)).color(muted()));
                ui.add_space(4.0);
                if button3d(ui, "대화 고르기", vec2(ui.available_width(), 44.0), PRIMARY, true).clicked() {
                    self.tab = Tab::Practice;
                }
            });
            ui.add_space(12.0);
        }
        // mistake notebook
        {
            let n = self.p.notebook.len();
            card_frame().show(ui, |ui| {
                ui.set_width(w - 40.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    paint_note(ui.painter(), r.center(), 26.0, RED);
                    ui.label(RichText::new("오답 노트").font(bold(17.0)));
                });
                let msg = if n > 0 {
                    format!("틀린 문제 {}개가 기다리고 있어요. 두 번 연달아 맞히면 졸업해요.", n)
                } else {
                    "틀린 문제가 없어요. 레슨에서 틀리면 여기에 모여요.".to_string()
                };
                ui.label(RichText::new(msg).font(font(14.0)).color(muted()));
                if n > 0 {
                    ui.add_space(4.0);
                    if button3d(ui, "틀린 문제 다시 풀기", vec2(ui.available_width(), 44.0), RED, true).clicked() {
                        self.start(LessonKind::Mistakes, now);
                    }
                }
            });
            ui.add_space(12.0);
        }
        // phrase of the day
        let all: Vec<(usize, usize)> = UNITS.iter().enumerate().flat_map(|(u, unit)| (0..unit.sentences.len()).map(move |s| (u, s))).collect();
        let (u, s) = all[(today().rem_euclid(all.len() as i32)) as usize];
        let sent = &UNITS[u].sentences[s];
        let female = self.p.female();
        card_frame().show(ui, |ui| {
            ui.set_width(w - 40.0);
            ui.label(RichText::new("오늘의 표현").font(bold(17.0)));
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if speaker_button(ui, 44.0, PRIMARY).clicked() {
                    self.audio.speak(&lesson::sentence_thai(sent, female), false);
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(lesson::sentence_thai(sent, female)).font(bold(22.0)).color(fg()));
                    ui.label(RichText::new(lesson::sentence_pron(sent, female)).font(font(14.0)).color(muted()));
                    ui.label(RichText::new(lesson::sentence_tones(sent, female)).font(bold(14.0)).color(TONE));
                });
            });
            ui.label(RichText::new(sent.korean()).font(font(15.0)));
        });
        ui.add_space(12.0);
        // tip
        card_frame().show(ui, |ui| {
            ui.set_width(w - 40.0);
            ui.label(RichText::new("알아 두면 좋아요").font(bold(15.0)));
            ui.label(
                RichText::new("한글 발음이 같아도 성조가 다르면 다른 말이에요. ไม่ 마이↘ (아니다), ไหม 마이↗ (질문), ใหม่ 마이↓ (새로운). 주황색 화살표가 성조예요.")
                    .font(font(14.0))
                    .color(muted()),
            );
        });
    }
}

// ---------------------------------------------------------------- learn tab (path)

impl App {
    fn learn_tab(&mut self, ui: &mut Ui, now: f64) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 560.0f32.min(full - 48.0);
            let left = ui.max_rect().left() + (full - col_w) / 2.0;
            ui.add_space(24.0);
            let current = self.p.current();
            if full < 760.0 || self.force_narrow {
                ui.add_space(0.0);
                let pad = ((full - col_w) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        self.mobile_cards(ui, now, col_w);
                    });
                });
            }
            let mut start: Option<(usize, usize)> = None;
            let mut locked_click = false;
            for (u, unit) in UNITS.iter().enumerate() {
                let color = rgb(unit.color);
                // course level heading at the start of each level
                if let Some((name, desc)) = crate::data::level_start(u) {
                    let (row, _) = ui.allocate_exact_size(vec2(full, if u == 0 { 56.0 } else { 80.0 }), Sense::hover());
                    let p = ui.painter();
                    let y = row.bottom() - 30.0;
                    let g = p.layout_no_wrap(format!("{name} 과정 · {desc}"), bold(15.0), muted());
                    let tw = g.size().x + 30.0;
                    let cx = left + col_w / 2.0;
                    p.line_segment([Pos2::new(left, y), Pos2::new(cx - tw / 2.0, y)], Stroke::new(2.0, border()));
                    p.line_segment([Pos2::new(cx + tw / 2.0, y), Pos2::new(left + col_w, y)], Stroke::new(2.0, border()));
                    p.galley(Pos2::new(cx - g.size().x / 2.0, y - g.size().y / 2.0), g, muted());
                }
                // banner
                let (row, _) = ui.allocate_exact_size(vec2(full, 92.0), Sense::hover());
                let banner = Rect::from_min_size(Pos2::new(left, row.top()), vec2(col_w, 88.0));
                // tapping the banner shows the unit's tips
                let banner_tap = ui.interact(banner, ui.scope_id().with(("banner", u)), Sense::click());
                let paid_locked = self.paywall_locks(u);
                let unlocked = !paid_locked && (self.p.done[u] > 0 || current.map(|c| c.0 == u).unwrap_or(false) || u == 0);
                let bc = if unlocked { color } else { faint() };
                let p = ui.painter();
                soft_shadow(p, banner, CornerRadius::same(22), 1.2);
                p.rect_filled(banner, CornerRadius::same(22), bc);
                p.rect_filled(Rect::from_min_max(banner.min, Pos2::new(banner.max.x, banner.min.y + banner.height() * 0.5)), CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 }, Color32::from_white_alpha(14));
                if col_w >= 420.0 {
                    paint_diamond_row(p, banner.left_bottom() + vec2(30.0, -9.0), (col_w / 22.0) as usize - 2, 22.0, 4.5, Color32::from_white_alpha(38));
                }
                p.text(banner.left_top() + vec2(22.0, if col_w < 420.0 { 10.0 } else { 18.0 }), Align2::LEFT_TOP, format!("단원 {} · {}", u + 1, crate::data::level_name(u)), bold(14.0), Color32::from_white_alpha(225));
                p.text(banner.left_top() + vec2(22.0, if col_w < 420.0 { 32.0 } else { 38.0 }), Align2::LEFT_TOP, unit.title, bold(if col_w < 420.0 { 21.0 } else { 23.0 }), WHITE);
                if col_w < 420.0 {
                    p.text(banner.left_top() + vec2(22.0, 62.0), Align2::LEFT_TOP, unit.desc, font(12.0), Color32::from_white_alpha(235));
                } else {
                    p.text(banner.right_center() + vec2(-22.0, 0.0), Align2::RIGHT_CENTER, unit.desc, font(14.0), Color32::from_white_alpha(235));
                }
                let doneu = self.p.done[u] as usize;
                p.text(
                    banner.right_top() + vec2(-22.0, 16.0),
                    Align2::RIGHT_TOP,
                    if paid_locked { "전체 열기".to_string() } else { format!("{}/{}", doneu, LESSONS_PER_UNIT) },
                    bold(14.0),
                    Color32::from_white_alpha(225),
                );
                if !crate::tips::of(u).is_empty() && !paid_locked {
                    let p = ui.painter();
                    let tip_pos = if col_w < 420.0 { banner.right_bottom() + vec2(-22.0, -18.0) } else { banner.right_bottom() + vec2(-22.0, -14.0) };
                    p.text(tip_pos, Align2::RIGHT_CENTER, "요점 보기 ›", bold(12.0), Color32::from_white_alpha(230));
                }
                if banner_tap.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if paid_locked {
                        self.show_paywall = true;
                    } else if !crate::tips::of(u).is_empty() {
                        self.tip_unit = Some((u, false));
                    }
                }
                ui.add_space(26.0);
                let sign = if u % 2 == 0 { -1.0 } else { 1.0 };
                let offsets = [0.0, 62.0, 96.0, 62.0, 0.0];
                let mut prev_node: Option<Pos2> = None;
                for l in 0..LESSONS_PER_UNIT {
                    let (row, _) = ui.allocate_exact_size(vec2(full, 100.0), Sense::hover());
                    let c = Pos2::new(left + col_w / 2.0 + sign * offsets[l], row.center().y);
                    let state = if paid_locked {
                        0
                    } else if l < doneu {
                        1
                    } else if current == Some((u, l)) {
                        2
                    } else {
                        0
                    };
                    let node = Rect::from_center_size(c, vec2(78.0, 78.0));
                    if state == 2 && self.scroll_to_current {
                        self.scroll_to_current = false;
                        if u == 0 {
                            // the first unit sits right under the 오늘 할 일 card: show the top of the page
                            ui.scroll_to_rect(Rect::from_min_size(ui.max_rect().min, vec2(1.0, 1.0)), Some(Align::Min));
                        } else {
                            // only as far as needed: a lesson already on screen stays put
                            ui.scroll_to_rect(node.expand(60.0), None);
                        }
                    }
                    let resp = ui.interact(node, ui.scope_id().with(("node", u, l)), Sense::click());
                    let p = ui.painter();
                    let r = 36.0;
                    let (face, edge) = match state {
                        0 => (locked(), darken(locked(), 0.85)),
                        _ => (color, darken(color, 0.78)),
                    };
                    let pressed = resp.is_pointer_button_down_on() && state != 0;
                    let lift = if pressed { 6.0 } else { 0.0 };
                    // dotted path from the previous node (only the middle part, clear of both nodes)
                    if let Some(pc) = prev_node {
                        for k in 0..4 {
                            let t = 0.36 + 0.093 * k as f32;
                            let dot = pc + (c - pc) * t;
                            p.circle_filled(dot, 3.0, if state == 0 { track() } else { lighten(color, 0.45) });
                        }
                    }
                    prev_node = Some(c);
                    if state == 2 {
                        // ring
                        let mut ring = diamond_points(c + vec2(0.0, 3.0), r + 13.0, 1.45);
                        ring.push(ring[0]);
                        p.add(egui::Shape::line(ring.clone(), Stroke::new(5.0, track())));
                        // the first quarter of the ring, in the unit's colour
                        let part: Vec<Pos2> = ring[30..].iter().chain(ring[..1].iter()).copied().collect();
                        p.add(egui::Shape::line(part, Stroke::new(5.0, color)));
                    }
                    let _ = edge;
                    if state == 0 {
                        // locked: a quiet outline instead of a heavy grey block
                        let mut outline = diamond_points(c, r + 1.0, 1.4);
                        p.add(egui::Shape::convex_polygon(outline.clone(), surface(), Stroke::NONE));
                        outline.push(outline[0]);
                        p.add(egui::Shape::line(outline, Stroke::new(2.0, border())));
                    } else {
                        paint_diamond(p, c + vec2(0.0, 6.0), r + 3.0, Color32::from_rgba_unmultiplied(40, 44, 90, if is_dark() { 60 } else { 24 }));
                        let fc = if resp.hovered() { lighten(face, 0.08) } else { face };
                        paint_diamond(p, c + vec2(0.0, lift), r + 3.0, fc);
                    }
                    let ic = c + vec2(0.0, lift);
                    let review = l == LESSONS_PER_UNIT - 1;
                    match state {
                        1 => {
                            if review {
                                paint_trophy(p, ic, 38.0, GOLD);
                            } else {
                                paint_check(p, ic, 32.0, WHITE, 7.0);
                            }
                        }
                        2 => {
                            if review {
                                paint_trophy(p, ic, 38.0, WHITE);
                            } else {
                                paint_star(p, ic, 18.0, WHITE);
                            }
                        }
                        _ => {
                            if review {
                                paint_trophy(p, ic, 38.0, faint());
                            } else {
                                paint_lock(p, ic, 30.0, faint());
                            }
                        }
                    }
                    if state == 2 {
                        let bob = (now * 3.0).sin() as f32 * 3.0;
                        let label = if l == 0 && u == 0 && self.p.lessons_done == 0 { "시작하기" } else { "시작" };
                        let g = p.layout_no_wrap(label.into(), bold(15.0), color);
                        let br = Rect::from_center_size(c + vec2(0.0, -r - 34.0 + bob), g.size() + vec2(26.0, 18.0));
                        p.rect_filled(br.translate(vec2(0.0, 3.0)), CornerRadius::same(10), border());
                        p.rect_filled(br, CornerRadius::same(10), surface());
                        p.rect_stroke(br, CornerRadius::same(10), Stroke::new(2.0, border()), StrokeKind::Inside);
                        let tip = br.center_bottom();
                        p.add(egui::Shape::convex_polygon(
                            vec![tip + vec2(-8.0, -1.0), tip + vec2(8.0, -1.0), tip + vec2(0.0, 8.0)],
                            surface(),
                            Stroke::NONE,
                        ));
                        p.line_segment([tip + vec2(-8.0, 0.0), tip + vec2(0.0, 8.0)], Stroke::new(2.0, border()));
                        p.line_segment([tip + vec2(8.0, 0.0), tip + vec2(0.0, 8.0)], Stroke::new(2.0, border()));
                        p.galley(br.center() - g.size() / 2.0, g, color);
                    }
                    // mascot beside the path
                    if l == 2 && (state != 0 || (u == 0 && !paid_locked)) {
                        let mc = Pos2::new(left + col_w / 2.0 - sign * 150.0, row.center().y + 10.0);
                        paint_mascot(p, mc, 34.0, state == 1);
                    }
                    let hover = if review { "단원 복습 · +20 XP" } else { "레슨 · +10 XP" };
                    let resp = if paid_locked {
                        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("전체 단원 열기")
                    } else if state != 0 {
                        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("{} {}/{} · {}", unit.title, l + 1, LESSONS_PER_UNIT, hover))
                    } else {
                        resp.on_hover_text("앞의 레슨을 먼저 끝내세요")
                    };
                    if resp.clicked() {
                        if paid_locked {
                            self.show_paywall = true;
                        } else if state == 0 {
                            locked_click = true;
                        } else {
                            start = Some((u, l));
                        }
                    }
                }
                ui.add_space(30.0);
            }
            let (row, _) = ui.allocate_exact_size(vec2(full, 80.0), Sense::hover());
            ui.painter().text(row.center(), Align2::CENTER_CENTER, "새 단원이 곧 추가될 예정이에요", font(15.0), muted());
            if let Some((u, l)) = start {
                self.try_start(u, l, now);
            }
            if locked_click {
                self.toast("앞의 레슨을 먼저 끝내야 열려요", now);
            }
        });
    }
}

/// Korean initial consonants for finding words by the first letter of their meaning
/// (doubled ones count with the plain one: ㄲ → ㄱ).
const INITIALS: [char; 14] = ['ㄱ', 'ㄴ', 'ㄷ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅅ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];

/// Which of INITIALS the first Hangul syllable of `text` starts with ("(남성) 존댓말 끝" → ㄴ, "3 (셋)" → ㅅ).
fn korean_initial(text: &str) -> Option<usize> {
    let c = text.chars().find(|c| ('가'..='힣').contains(c))?;
    // the 19 initial consonants of Hangul syllables, mapped onto INITIALS
    const MAP: [usize; 19] = [0, 0, 1, 2, 2, 3, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13];
    Some(MAP[((c as u32 - 0xAC00) / 588) as usize])
}

/// Short phone screens (most phones held upright, e.g. 360x640 or 411x731 dp): lessons tighten their
/// spacing so all four answers and the word tiles fit above the buttons without scrolling.
fn compact(ctx: &egui::Context) -> bool {
    ctx.content_rect().height() < 800.0
}

// ---------------------------------------------------------------- letters tab

impl App {
    fn page_header(ui: &mut Ui, title: &str, sub: &str) {
        ui.add_space(26.0);
        // the little elephant sits at the right end of the title line
        ui.label(RichText::new(title).font(bold(28.0)));
        ui.label(RichText::new(sub).font(font(15.0)).color(muted()));
        ui.add_space(14.0);
    }

    fn letters_tab(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 700.0f32.min(full - 48.0);
            let pad = ((full - col_w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    Self::page_header(ui, "알파벳 학습", "태국 글자를 눌러 소리를 들어 보고, 아래 퀴즈로 연습해 보세요.");
                    ui.label(RichText::new("퀴즈 (각 10문제)").font(bold(20.0)));
                    ui.add_space(6.0);
                    let now = ui.input(|i| i.time);
                    for (group, items) in [
                        (
                            "글자와 소리",
                            &[
                                ("자음 이름 읽기", LessonKind::Letters),
                                ("자음 계급 맞추기", LessonKind::ConsonantClass),
                                ("모음 소리 맞추기", LessonKind::Vowels),
                                ("받침 소리 맞추기", LessonKind::Finals),
                                ("성조 규칙 맞추기", LessonKind::ToneRules),
                            ][..],
                        ),
                        (
                            "읽기 연습",
                            &[
                                ("단어 글자 맞추기", LessonKind::Spelling),
                                ("단어 읽기 연습", LessonKind::Reading),
                                ("문장 읽기 (뜻 고르기)", LessonKind::SentenceReading),
                                ("표지판 읽기", LessonKind::Signs),
                                ("태국 숫자 읽기", LessonKind::Digits),
                            ][..],
                        ),
                    ] {
                        ui.label(RichText::new(group).font(font(14.0)).color(muted()));
                        ui.add_space(2.0);
                        for (label, kind) in items {
                            if outline_button(ui, label, vec2(col_w.min(420.0), 48.0), fg()).clicked() {
                                self.start(*kind, now);
                            }
                            ui.add_space(6.0);
                        }
                        ui.add_space(4.0);
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("글자표").font(bold(20.0)));
                    ui.label(RichText::new("글자를 눌러 소리를 들어 보세요. 자음은 성조 규칙에 따라 세 무리로 나뉘어요.").font(font(14.0)).color(muted()));
                    ui.add_space(8.0);
                    // pages: 0 basic consonants, 1 other consonants, 2 vowels, 3 final sounds, 4 the five tones, 5 tone rules
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for (v, label) in [(0u8, "자음 28자"), (1, "자음 16자"), (2, "모음 23개"), (3, "받침 8개"), (4, "성조 5개"), (5, "성조 규칙"), (6, "특수 표기"), (7, "태국 숫자")] {
                            let sel = self.letters_page == v;
                            let r = if sel {
                                button3d(ui, label, vec2(108.0, 44.0), PRIMARY, true)
                            } else {
                                outline_button(ui, label, vec2(108.0, 44.0), muted())
                            };
                            if r.clicked() {
                                self.letters_page = v;
                            }
                        }
                    });
                    ui.add_space(12.0);
                    if self.letters_page <= 1 {
                        let classes = [(PRIMARY, "중자음"), (ORANGE, "고자음"), (BLUE, "저자음")];
                        ui.horizontal(|ui| {
                            for (c, label) in classes {
                                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 6.0, c);
                                ui.label(RichText::new(label).font(font(14.0)).color(muted()));
                                ui.add_space(10.0);
                            }
                        });
                        ui.add_space(8.0);
                        let per_row = ((col_w + 10.0) / (128.0 + 10.0)).floor().max(1.0) as usize;
                        // widen the cells so a row fills the column
                        let cell = vec2(((col_w - 10.0 * (per_row as f32 - 1.0)) / per_row as f32).floor().min(190.0), 132.0);
                        let list: &[crate::data::Consonant] = if self.letters_page == 0 { CONSONANTS } else { crate::data::CONSONANTS_MORE };
                        if self.letters_page == 1 {
                            ui.label(RichText::new("자주 쓰지 않는 글자들이에요. ฃ ฅ 두 글자는 지금은 쓰지 않아요. 눌러서 이름을 들어 보세요.").font(font(14.0)).color(muted()));
                            ui.add_space(6.0);
                        }
                        for row in list.chunks(per_row) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                for cons in row {
                                    let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                                    let p = ui.painter();
                                    let col = [PRIMARY, ORANGE, BLUE][cons.class as usize];
                                    let face = Rect::from_min_max(rect.min, rect.max - vec2(0.0, 3.0));
                                    soft_shadow(p, face, CornerRadius::same(16), 0.6);
                                    p.rect_filled(face, CornerRadius::same(16), if resp.hovered() { lighten(col, 0.9) } else { surface() });
                                    p.rect_stroke(face, CornerRadius::same(16), Stroke::new(1.2, if resp.hovered() { lighten(col, 0.4) } else { border() }), StrokeKind::Inside);
                                    p.text(face.center_top() + vec2(0.0, 12.0), Align2::CENTER_TOP, cons.letter, bold(42.0), col);
                                    p.text(face.center_top() + vec2(0.0, 72.0), Align2::CENTER_TOP, cons.name_pron, bold(14.0), fg());
                                    p.text(face.center_top() + vec2(0.0, 93.0), Align2::CENTER_TOP, format!("{} · {}", cons.sound, cons.meaning), font(12.0), muted());
                                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.audio.speak(cons.name, true);
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }
                    } else if self.letters_page == 2 {
                        ui.label(RichText::new("모음은 짧은 소리와 긴 소리가 따로 있어요. 짧고 긴 차이가 단어의 뜻과 성조를 바꿔요. 아래는 자음 ก 위에 모음을 얹은 모양이에요(ก 자리에는 어떤 자음이든 올 수 있어요).").font(font(14.0)).color(muted()));
                        ui.add_space(8.0);
                        for v in VOWELS {
                            card_frame().inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                                ui.set_width(col_w - 32.0);
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(92.0, 52.0), Sense::hover());
                                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, v.form, bold(28.0), ORANGE);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(v.sound).font(bold(15.0)));
                                        ui.label(RichText::new(format!("예: {}  ({})", v.example, v.example_pron)).font(font(15.0)).color(muted()));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if small_speaker(ui, BLUE).clicked() {
                                            self.audio.speak(v.example, true);
                                        }
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        }
                    } else if self.letters_page == 3 {
                        self.finals_page(ui, col_w);
                    } else if self.letters_page == 4 {
                        ui.label(RichText::new("태국어에는 성조가 5개 있어요. 한글로 똑같이 '마이'라고 써도, 성조가 다르면 전혀 다른 말이 돼요. 눌러서 들어 보세요.").font(font(15.0)).color(muted()));
                        ui.add_space(8.0);
                        for t in TONES {
                            card_frame().inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
                                ui.set_width(col_w - 40.0);
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                                    let p = ui.painter();
                                    p.rect_filled(r, CornerRadius::same(14), lighten(TONE, 0.85));
                                    p.text(r.center(), Align2::CENTER_CENTER, t.mark, bold(30.0), TONE);
                                    ui.add_space(8.0);
                                    ui.vertical(|ui| {
                                        ui.set_width(250.0);
                                        ui.add_space(6.0);
                                        ui.label(RichText::new(t.name).font(bold(17.0)));
                                        ui.label(RichText::new(t.how).font(font(14.0)).color(muted()));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if small_speaker(ui, BLUE).clicked() {
                                            self.audio.speak(t.example, true);
                                        }
                                        ui.vertical(|ui| {
                                            ui.add_space(6.0);
                                            ui.label(RichText::new(format!("{}  {}{}", t.example, t.example_pron, t.mark)).font(bold(20.0)));
                                            ui.label(RichText::new(t.example_ko).font(font(14.0)).color(muted()));
                                        });
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        }
                        ui.add_space(8.0);
                        card_frame().show(ui, |ui| {
                            ui.set_width(col_w - 40.0);
                            ui.label(RichText::new("성조는 어떻게 정해질까요?").font(bold(17.0)));
                            ui.label(
                                RichText::new(
                                    "글자의 자음 무리(중자음·고자음·저자음), 성조 기호(่ ้ ๊ ๋), 음절이 끝나는 방식이 합쳐져 성조가 정해져요. \
                                     처음에는 규칙보다 단어마다 붙은 주황색 화살표를 보고 소리를 따라 하며 익히는 게 쉬워요.",
                                )
                                .font(font(14.0))
                                .color(muted()),
                            );
                        });
                    } else if self.letters_page == 5 {
                        self.tone_rules_page(ui, col_w);
                    } else if self.letters_page == 6 {
                        self.specials_page(ui, col_w);
                    } else {
                        self.digits_page(ui, col_w);
                    }
                    ui.add_space(30.0);
                });
            });
        });
    }

    /// Profile "정보" sections: learning summary, notice about AI voice and checking, licenses.
    /// Reads the learner's recording and the native clip and works out their pitch shapes.
    fn analyze_voice(&mut self, text: &str) {
        self.rec_mine = notify::rec_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| crate::pitch::parse_wav(&b))
            .map(|pcm| crate::pitch::shape(&pcm, 60))
            .unwrap_or_default();
        self.rec_native = crate::audio::clip_pcm(text).map(|pcm| crate::pitch::shape(&pcm, 60)).unwrap_or_default();
    }

    /// The learner stopped (or the time ran out): keep the recording if there is one and analyse it.
    fn finish_recording(&mut self, text: &str) {
        notify::rec_stop();
        if notify::rec_has() {
            self.rec = RecUi::Have;
            self.analyze_voice(text);
        } else {
            self.rec = RecUi::Idle;
        }
    }

    /// The backup text: a header line and the whole learning record.
    fn backup_code(&self) -> String {
        format!("{}\n{}", BACKUP_HEADER, ron::to_string(&self.p).unwrap_or_default())
    }

    fn parse_backup(text: &str) -> Result<Progress, String> {
        let text = text.trim();
        let body = text.strip_prefix(BACKUP_HEADER).ok_or("사왓디 백업 코드가 아니에요. 코드를 다시 복사해 주세요")?;
        ron::from_str::<Progress>(body.trim()).map_err(|_| "백업 코드가 깨졌어요. 처음부터 끝까지 복사했는지 확인해 주세요".to_string())
    }

    /// Books (or cancels) the daily reminders to match the saved settings.
    /// Android home-screen widget: today's review count and the streak.
    fn push_widget(&self) {
        if self.demo || self.shot.is_some() {
            return;
        }
        let due = (self.p.due_count() + self.p.due_sentences().len()) as u32;
        notify::widget_update(due, self.p.streak_now(), self.p.last_day == today());
    }

    /// The reminder messages, with the learner's own numbers where they help
    /// (one message is shown per day, in turn).
    fn reminder_messages(&self) -> Vec<String> {
        let mut m: Vec<String> = notify::MESSAGES.iter().map(|s| s.to_string()).collect();
        // what will be due by tomorrow: words and sentences
        let t = today() + 1;
        let words = UNITS
            .iter()
            .enumerate()
            .flat_map(|(u, unit)| (0..unit.words.len()).map(move |i| (u, i)))
            .filter(|&(u, i)| self.p.word_learned(u, i) && self.p.stat(u, i).map(|s| s.due <= t).unwrap_or(true))
            .count();
        let sentences = self.p.sstats.values().filter(|s| s.due <= t).count();
        if words + sentences > 0 && m.len() > 2 {
            m[2] = format!("복습할 단어·문장 {}개가 기다리고 있어요", words + sentences);
        }
        let streak = self.p.streak_now();
        if streak >= 2 && m.len() > 4 {
            m[4] = format!("연속 학습 {}일째예요. 오늘도 이어 가 볼까요?", streak);
        }
        m
    }

    fn sync_reminder(&self) {
        if self.p.reminder_on {
            notify::schedule_messages(self.p.reminder_min, &self.reminder_messages(), self.p.last_day == today());
        } else {
            notify::cancel();
        }
    }

    fn about_sections(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
        ui.label(RichText::new("정보").font(bold(20.0)));
        ui.add_space(4.0);
        egui::CollapsingHeader::new(RichText::new("학습 알림").font(bold(17.0))).default_open(true).show(ui, |ui| {
            if !notify::supported() {
                ui.label(RichText::new("학습 알림은 휴대폰에서만 쓸 수 있어요.").font(font(14.0)).color(muted()));
                return;
            }
            let mut changed = false;
            let mut on = self.p.reminder_on;
            if ui.checkbox(&mut on, RichText::new("매일 학습 알림 받기").font(font(15.0))).changed() {
                self.p.reminder_on = on;
                if on {
                    notify::request_permission();
                }
                changed = true;
            }
            if self.p.reminder_on {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("알림 시각  {}", notify::time_text(self.p.reminder_min))).font(font(15.0)));
                    if ui.button(RichText::new("−30분").font(font(14.0))).clicked() {
                        self.p.reminder_min = (self.p.reminder_min + 24 * 60 - 30) % (24 * 60);
                        changed = true;
                    }
                    if ui.button(RichText::new("+30분").font(font(14.0))).clicked() {
                        self.p.reminder_min = (self.p.reminder_min + 30) % (24 * 60);
                        changed = true;
                    }
                });
                if ui.button(RichText::new("알림 시험").font(font(14.0))).clicked() {
                    notify::request_permission();
                    notify::test();
                }
            }
            ui.add_space(2.0);
            ui.label(RichText::new("정해 둔 시각 무렵에 알림이 한 번 와요(절전 때문에 최대 1시간 늦을 수 있어요). 그날 이미 공부했으면 쉬고, 앱을 7일 동안 열지 않으면 알림이 멈춰요. 알림이 오지 않으면 휴대폰 설정에서 알림을 허용해 주세요.").font(font(14.0)).color(muted()));
            if changed {
                self.sync_reminder();
            }
        });
        if notify::paywall_enabled() {
            egui::CollapsingHeader::new(RichText::new("전체 단원 · 구매 복원").font(bold(17.0))).show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                if self.owned {
                    ui.label(RichText::new("전체 단원이 열려 있어요. 구매해 주셔서 감사해요!").font(font(14.0)));
                } else {
                    ui.label(RichText::new(format!("단원 1~{}은 무료예요. 한 번 결제하면 모든 단원이 열려요(구독 아님).", FREE_UNITS)).font(font(14.0)).color(muted()));
                    if button3d(ui, "전체 단원 열기", vec2(220.0, 46.0), PRIMARY, true).clicked() {
                        self.show_paywall = true;
                    }
                }
                ui.add_space(4.0);
                ui.label(RichText::new("앱을 다시 설치했거나 새 폰이라면, 구매할 때 쓴 구글 계정으로 로그인한 상태에서 아래 버튼을 눌러 주세요.").font(font(14.0)).color(muted()));
                if outline_button(ui, "구매 복원", vec2(200.0, 44.0), fg()).clicked() {
                    notify::billing_refresh();
                    self.toast("구글 플레이에서 구매 내역을 확인하고 있어요", now);
                }
            });
        }
        egui::CollapsingHeader::new(RichText::new("학습 기록 백업").font(bold(17.0))).show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            ui.label(RichText::new("폰을 바꾸거나 앱을 다시 설치하기 전에 백업 코드를 복사해 메모 앱이나 메시지(나에게 보내기)에 붙여 두세요. 새 기기에서 코드를 복사한 뒤 '불러오기'를 누르면 기록이 돌아와요. 코드는 이 기기 밖으로 자동 전송되지 않아요.").font(font(14.0)).color(muted()));
            ui.add_space(4.0);
            if outline_button(ui, "백업 코드 복사", vec2(200.0, 44.0), fg()).clicked() {
                let code = self.backup_code();
                if !notify::clip_set(&code) {
                    ui.ctx().copy_text(code);
                }
                self.toast("백업 코드를 복사했어요", now);
            }
            if !notify::supported() {
                ui.add_space(4.0);
                ui.label(RichText::new("불러오기: 코드를 아래 칸에 붙여 넣으세요.").font(font(14.0)).color(muted()));
                ui.add(egui::TextEdit::multiline(&mut self.backup_input).desired_rows(3).desired_width(f32::INFINITY));
            }
            ui.add_space(4.0);
            if outline_button(ui, if notify::supported() { "클립보드에서 불러오기" } else { "붙여 넣은 코드로 불러오기" }, vec2(260.0, 44.0), fg()).clicked() {
                let text = if notify::supported() { notify::clip_get().unwrap_or_default() } else { self.backup_input.clone() };
                match Self::parse_backup(&text) {
                    Ok(p) => self.backup_pending = Some(p),
                    Err(e) => self.toast(&e, now),
                }
            }
            if let Some(p) = self.backup_pending.clone() {
                ui.add_space(4.0);
                let finished = p.done.iter().filter(|&&d| d as usize >= LESSONS_PER_UNIT).count();
                ui.label(RichText::new(format!("이 백업: 끝낸 레슨 {}개, 끝낸 단원 {}개, 연속 {}일. 지금 기록을 이걸로 바꿀까요?", p.lessons_done, finished, p.streak)).font(font(14.0)).color(RED));
                ui.horizontal(|ui| {
                    if button3d(ui, "바꾸기", vec2(120.0, 44.0), RED, true).clicked() {
                        let muted = self.p.muted;
                        self.p = p;
                        self.p.muted = muted;
                        self.p.fix();
                        self.backup_pending = None;
                        self.backup_input.clear();
                        self.sync_reminder();
                        self.toast("학습 기록을 불러왔어요", now);
                        self.save_now = true;
                    }
                    if outline_button(ui, "취소", vec2(120.0, 44.0), fg()).clicked() {
                        self.backup_pending = None;
                    }
                });
            }
        });
        egui::CollapsingHeader::new(RichText::new("학습 요약").font(bold(17.0))).show(ui, |ui| {
            let p = &self.p;
            let finished = p.done.iter().filter(|&&d| d as usize >= LESSONS_PER_UNIT).count();
            let tried = p.stats.len();
            let strong = p.stats.values().filter(|w| w.level >= 4).count();
            let (right, wrong) = p.stats.values().fold((0u32, 0u32), |a, w| (a.0 + w.right, a.1 + w.wrong));
            let acc = if right + wrong > 0 { right * 100 / (right + wrong) } else { 0 };
            let t = today();
            let week: u32 = (0..7).map(|k| p.xp_by_day.get(&(t - k)).copied().unwrap_or(0)).sum();
            let lines = [
                format!("끝낸 단원  {} / {}", finished, UNITS.len()),
                format!("끝낸 레슨  {}  (만점 {})", p.lessons_done, p.perfect_lessons),
                format!("만난 단어  {}  (익힘 {})", tried, strong),
                format!("정답률  {}%  (맞음 {} · 틀림 {})", acc, right, wrong),
                format!("오답 노트  {}개", p.notebook.len()),
                format!("연속 학습  {}일  (최고 {}일)", p.streak, p.best_streak),
                format!("경험치  합계 {}  (최근 7일 {})", p.xp_total, week),
                format!("앱 버전 {} · {}", APP_VERSION, std::env::consts::OS),
            ];
            for l in lines {
                ui.label(RichText::new(l).font(font(15.0)));
            }
            ui.add_space(4.0);
            ui.label(RichText::new("시험 사용에 참여 중이라면 이 화면을 캡처해서 보내 주세요. 이 정보는 기기 밖으로 자동 전송되지 않아요.").font(font(14.0)).color(muted()));
        });
        egui::CollapsingHeader::new(RichText::new("음성과 내용 안내").font(bold(17.0))).show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            for l in [
                "태국어 음성은 AI 음성 합성(Google Cloud Chirp 3 HD)으로 만들었어요. 사람이 녹음한 것이 아니라서 발음이나 성조가 어색한 곳이 있을 수 있어요.",
                "단어, 문장, 한글 발음, 성조 표시는 AI의 도움으로 만들었고 태국어 원어민의 검수가 아직 끝나지 않았어요. 틀린 곳을 발견하면 알려 주세요.",
                "한글 발음은 근사치예요. 한글로는 태국어의 성조와 길이를 모두 나타낼 수 없어요.",
                "이 앱은 카메라, 위치 같은 권한을 쓰지 않아요. 학습 알림을 켤 때 알림 권한을, '내 소리 녹음'을 처음 누를 때 마이크 권한을 물어봐요. 녹음은 이 기기 안에 잠깐 저장되고 레슨을 나가면 지워지며, 어디로도 전송되지 않아요. 학습 기록은 이 기기 안에만 저장돼요.",
            ] {
                ui.label(RichText::new(l).font(font(14.0)));
                ui.add_space(4.0);
            }
        });
        egui::CollapsingHeader::new(RichText::new("오픈소스 라이선스").font(bold(17.0))).show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            ui.label(RichText::new(include_str!("../assets/legal/licenses.txt")).font(font(12.0)).color(muted()));
        });
    }

    /// "특수 표기" page: letter clusters, leading ห and อ, silent letters, the repeat sign.
    fn specials_page(&mut self, ui: &mut Ui, col_w: f32) {
        ui.label(RichText::new("글자를 읽다 보면 규칙대로 읽히지 않는 모양이 나와요. 다섯 가지만 알면 대부분 읽을 수 있어요.").font(font(15.0)).color(muted()));
        ui.add_space(8.0);
        for sp in crate::data::SPECIALS {
            card_frame().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(col_w - 32.0);
                ui.label(RichText::new(sp.title).font(bold(17.0)).color(ORANGE));
                ui.label(RichText::new(sp.desc).font(font(14.0)).color(muted()));
                ui.add_space(6.0);
                for (th, pron, ko) in sp.examples {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(*th).font(bold(22.0)));
                        ui.label(RichText::new(format!("{} · {}", pron, ko)).font(font(14.0)).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if small_speaker(ui, BLUE).clicked() {
                                self.audio.speak(th, true);
                            }
                        });
                    });
                }
            });
            ui.add_space(8.0);
        }
    }

    /// "태국 숫자" page: the ten Thai digits.
    fn digits_page(&mut self, ui: &mut Ui, col_w: f32) {
        ui.label(RichText::new("태국에서는 가격표나 메뉴에 태국 숫자가 자주 나와요. 모양을 익혀 두면 편해요. 눌러서 읽는 소리를 들어 보세요.").font(font(15.0)).color(muted()));
        ui.add_space(8.0);
        for d in crate::data::DIGITS {
            card_frame().inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                ui.set_width(col_w - 32.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(64.0, 50.0), Sense::hover());
                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, d.glyph, bold(34.0), ORANGE);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{}  ·  {}", d.arabic, d.ko)).font(bold(15.0)));
                        ui.label(RichText::new(format!("{}  ({})", d.name, d.pron)).font(font(15.0)).color(muted()));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_speaker(ui, BLUE).clicked() {
                            self.audio.speak(d.name, true);
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
    }

    /// "받침 8개" page: every letter that can end a syllable makes one of eight sounds.
    fn finals_page(&mut self, ui: &mut Ui, col_w: f32) {
        ui.label(RichText::new("받침(음절 끝에 오는 자음)은 글자가 많아도 소리는 8가지뿐이에요. 같은 소리끼리 묶어서 외워 보세요.").font(font(15.0)).color(muted()));
        ui.add_space(8.0);
        for f in crate::data::FINALS {
            card_frame().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(col_w - 32.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(col_w - 120.0);
                        ui.label(RichText::new(f.sound).font(bold(20.0)).color(ORANGE));
                        ui.label(RichText::new(f.letters).font(bold(20.0)));
                        ui.label(RichText::new(format!("예: {}  {} · {}", f.example, f.example_pron, f.example_ko)).font(font(15.0)).color(muted()));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small_speaker(ui, BLUE).clicked() {
                            self.audio.speak(f.example, true);
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 32.0);
            ui.label(RichText::new("알아 두세요").font(bold(17.0)));
            ui.add_space(4.0);
            ui.label(RichText::new("ฉ ผ ฝ ห อ ฮ 같은 글자는 받침으로 거의 쓰이지 않아요. 받침 ร ล ฬ는 ㄴ 소리가 나요(예: บ้าน 반). 받침이 ㄱ ㄷ ㅂ이면 죽은 음절이라 성조 규칙이 달라져요.").font(font(14.0)).color(muted()));
        });
    }

    /// "성조 규칙" page: consonant class + syllable type + tone mark decide the tone.
    fn tone_rules_page(&mut self, ui: &mut Ui, col_w: f32) {
        ui.label(RichText::new("성조는 ① 자음 계급 ② 음절의 끝 ③ 성조 부호로 정해져요. 계급별 표를 보고 예시를 눌러 들어 보세요.").font(font(15.0)).color(muted()));
        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            ui.label(RichText::new("먼저 알아 둘 것").font(bold(17.0)));
            ui.add_space(4.0);
            for line in [
                "산 음절: 긴 모음이거나, 끝소리가 ㅇ ㄴ ㅁ 이 우(ง น ม ย ว)인 음절",
                "죽은 음절: 짧은 모음으로 끝나거나, 끝소리가 ㄱ ㅂ ㄷ(ก บ ด 등)인 음절",
                "성조 부호: ่ 마이 엑 · ้ 마이 토 · ๊ 마이 뜨리 · ๋ 마이 짜따와",
            ] {
                ui.label(RichText::new(line).font(font(14.0)).color(muted()));
            }
        });
        ui.add_space(8.0);
        for class in 0..3u8 {
            let col = [PRIMARY, ORANGE, BLUE][class as usize];
            card_frame().inner_margin(Margin::symmetric(18, 12)).show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                ui.label(RichText::new(crate::data::class_name(class)).font(bold(20.0)).color(col));
                ui.label(RichText::new(crate::data::class_letters(class)).font(bold(20.0)));
                ui.add_space(6.0);
                for r in TONE_RULES.iter().filter(|r| r.class == class) {
                    let t = tone_of(r.tone);
                    ui.label(RichText::new(r.when).font(font(14.0)).color(muted()));
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 36.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(rect, CornerRadius::same(10), lighten(TONE, 0.85));
                        p.text(rect.center(), Align2::CENTER_CENTER, t.map(|t| t.mark).unwrap_or(""), bold(22.0), TONE);
                        ui.label(RichText::new(t.map(|t| t.name).unwrap_or("")).font(bold(15.0)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if small_speaker(ui, BLUE).clicked() {
                                self.audio.speak(r.example, true);
                            }
                            ui.label(RichText::new(format!("{}  {} · {}", r.example, r.example_pron, r.example_ko)).font(font(15.0)));
                        });
                    });
                    ui.add_space(6.0);
                }
            });
            ui.add_space(8.0);
        }
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            ui.label(RichText::new("예외 두 가지").font(bold(17.0)));
            ui.add_space(4.0);
            ui.label(RichText::new("ห + 저자음(ง ญ น ม ย ร ล ว): 앞의 ห는 소리 나지 않고, 뒤 글자를 고자음처럼 읽어요. 예: หมู (무, 상승)").font(font(14.0)).color(muted()));
            ui.label(RichText::new("อ + ย: อยาก อยู่ อย่า อย่าง 네 단어는 อ가 소리 나지 않고, ย를 중자음처럼 읽어요.").font(font(14.0)).color(muted()));
            ui.add_space(4.0);
            ui.label(RichText::new("이 규칙은 처음엔 어려워요. 단어마다 붙은 주황색 화살표로 소리를 익히다가, 나중에 규칙으로 확인해 보세요.").font(font(14.0)).color(muted()));
        });
    }

    // ------------------------------------------------------------ mistake notebook tab

    fn practice_tab(&mut self, ui: &mut Ui, now: f64) {
        let mut start = false;
        let mut pick: Option<LessonKind> = None;
        let mut remove: Option<usize> = None;
        let mut speak: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 680.0f32.min(full - 48.0);
            let pad = ((full - col_w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    let n = self.p.notebook.len();
                    Self::page_header(ui, "연습", "배운 것을 다지고, 귀와 입을 여는 연습이에요");
                    if let Some(k) = self.practice_hub(ui, col_w) {
                        pick = Some(k);
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                        paint_note(ui.painter(), r.center(), 22.0, RED);
                        ui.label(RichText::new(format!("오답 노트 · {}개", n)).font(bold(17.0)));
                    });
                    if n == 0 {
                        ui.label(RichText::new("레슨에서 틀리거나 건너뛴 문제가 여기에 모여요. 지금은 하나도 없어요.").font(font(14.0)).color(muted()));
                        ui.add_space(30.0);
                        return;
                    }
                    ui.label(RichText::new("처음 시도에서 두 번 연달아 맞히면 노트에서 졸업해요").font(font(14.0)).color(muted()));
                    ui.add_space(6.0);
                    if button3d(ui, &format!("틀린 문제 다시 풀기 ({}개)", n.min(12)), vec2(col_w, 52.0), RED, true).clicked() {
                        start = true;
                    }
                    ui.add_space(12.0);
                    let female = self.p.female();
                    let order = self.p.notebook_order();
                    for (u, item, sentence) in order {
                        let Some(idx) = self.p.notebook.iter().position(|m| m.unit == u && m.item == item && m.sentence == sentence) else { continue };
                        let m = self.p.notebook[idx].clone();
                        let (th, pron, tones, ko) = if sentence {
                            let s = &UNITS[u].sentences[item];
                            (lesson::sentence_thai(s, female), lesson::sentence_pron(s, female), lesson::sentence_tones(s, female), s.korean())
                        } else {
                            let w = &UNITS[u].words[item];
                            (w.th.to_string(), w.pron.to_string(), crate::data::tone_marks(w.tone), w.ko.to_string())
                        };
                        card_frame().inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                            ui.set_width(col_w - 34.0);
                            ui.horizontal(|ui| {
                                if small_speaker(ui, BLUE).clicked() {
                                    speak = Some(th.clone());
                                }
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.set_width(if col_w >= 560.0 { col_w - 250.0 } else { col_w - 90.0 });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&th).font(bold(22.0)));
                                        ui.label(RichText::new(if sentence { "문장" } else { "단어" }).font(font(12.0)).color(muted()));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&pron).font(font(14.0)).color(muted()));
                                        ui.label(RichText::new(&tones).font(bold(14.0)).color(TONE));
                                    });
                                    ui.label(RichText::new(&ko).font(font(15.0)));
                                    ui.label(RichText::new(format!("단원 {} · {}", u + 1, UNITS[u].title)).font(font(12.0)).color(muted()));
                                });
                                if col_w >= 560.0 {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if outline_button(ui, "외웠어요", vec2(84.0, 38.0), muted()).on_hover_text("노트에서 빼기").clicked() {
                                            remove = Some(idx);
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(format!("{}번 틀림", m.wrong)).font(bold(14.0)).color(RED));
                                            ui.horizontal(|ui| {
                                                for k in 0..GRADUATE {
                                                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                                    ui.painter().circle_filled(r.center(), 6.0, if k < m.streak { GREEN } else { locked() });
                                                }
                                            });
                                        });
                                    });
                                }
                            });
                            if col_w < 560.0 {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{}번 틀림", m.wrong)).font(bold(14.0)).color(RED));
                                    for k in 0..GRADUATE {
                                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                        ui.painter().circle_filled(r.center(), 6.0, if k < m.streak { GREEN } else { locked() });
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if outline_button(ui, "외웠어요", vec2(84.0, 36.0), muted()).clicked() {
                                            remove = Some(idx);
                                        }
                                    });
                                });
                            }
                        });
                        ui.add_space(8.0);
                    }
                    ui.add_space(30.0);
                });
            });
        });
        if let Some(t) = speak {
            self.audio.speak(&t, false);
        }
        if let Some(i) = remove {
            self.p.notebook.remove(i);
            self.toast("오답 노트에서 뺐어요", now);
        }
        if start {
            self.start(LessonKind::Mistakes, now);
        }
        if let Some(kind) = pick {
            let locked = match kind {
                LessonKind::Scene { n } => crate::data::SCENES[n].turns.iter().any(|t| self.paywall_locks((t.1).0)),
                _ => false,
            };
            if locked {
                self.show_paywall = true;
            } else {
                self.start(kind, now);
            }
        }
    }

    /// One tappable row in a practice card: a title, a short line, and a chevron.
    fn practice_row(ui: &mut Ui, title: &str, sub: &str, first: bool) -> bool {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(10), hover());
        }
        if !first {
            p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, border()));
        }
        p.text(Pos2::new(rect.left() + 4.0, rect.top() + 19.0), Align2::LEFT_CENTER, title, bold(16.0), fg());
        p.text(Pos2::new(rect.left() + 4.0, rect.top() + 40.0), Align2::LEFT_CENTER, sub, font(13.0), muted());
        let (cx, cy) = (rect.right() - 12.0, rect.center().y);
        p.line_segment([Pos2::new(cx - 4.0, cy - 6.0), Pos2::new(cx + 2.0, cy)], Stroke::new(2.0, faint()));
        p.line_segment([Pos2::new(cx + 2.0, cy), Pos2::new(cx - 4.0, cy + 6.0)], Stroke::new(2.0, faint()));
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// The practice hub: review, listening drills, conversations, confusable words.
    fn practice_hub(&mut self, ui: &mut Ui, col_w: f32) -> Option<LessonKind> {
        let mut pick = None;
        let section = |ui: &mut Ui, title: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).font(bold(17.0)));
            ui.add_space(4.0);
        };
        let rows = |ui: &mut Ui, items: &[(LessonKind, &str, String)], pick: &mut Option<LessonKind>| {
            card_frame().inner_margin(Margin::symmetric(14, 4)).show(ui, |ui| {
                ui.set_width(col_w - 32.0);
                for (k, (kind, title, sub)) in items.iter().enumerate() {
                    if Self::practice_row(ui, title, sub, k == 0) {
                        *pick = Some(*kind);
                    }
                }
            });
            ui.add_space(12.0);
        };
        // review
        let (due_w, due_s) = (self.p.due_count(), self.p.due_sentences().len());
        if self.p.words_learned() > 0 {
            section(ui, "복습");
            let sub = match (due_w, due_s) {
                (0, 0) => "오늘 복습은 끝났어요 · 그래도 한 번 더".to_string(),
                (a, 0) => format!("다시 볼 때가 된 단어 {}개", a),
                (a, b) => format!("다시 볼 때가 된 단어 {}개 · 문장 {}개", a, b),
            };
            let mut items = vec![(LessonKind::Practice, "오늘의 복습", sub)];
            let n = self.p.notebook.len();
            if n > 0 {
                items.push((LessonKind::Mistakes, "틀린 문제 다시 풀기", format!("오답 노트 {}개 · 맨 아래에서 하나씩 볼 수 있어요", n)));
            }
            rows(ui, &items, &mut pick);
        }
        // listening
        section(ui, "듣기 훈련");
        rows(
            ui,
            &[
                (LessonKind::ToneEar, "성조 듣기", "ข้าว 밥과 ขาว 흰색처럼 성조로 구별해요".to_string()),
                (LessonKind::Prices, "가격 듣기", "시장·택시에서 들리는 바트 가격".to_string()),
                (LessonKind::Times, "시간 듣기", "บ่ายสองโมง, สองทุ่ม… 태국식 시간".to_string()),
                (LessonKind::Dates, "요일·날짜·전화번호 듣기", "요일, 날짜, 숫자를 하나씩 부르는 전화번호".to_string()),
            ],
            &mut pick,
        );
        // conversations
        section(ui, "대화");
        let scenes = crate::data::SCENES;
        let locks: Vec<bool> = (0..scenes.len()).map(|n| scenes[n].turns.iter().any(|t| self.paywall_locks((t.1).0))).collect();
        card_frame().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(col_w - 32.0);
            if crate::data::dialogues_open(&self.p.done).len() >= 3 && Self::practice_row(ui, "짧은 대화", "상대의 말을 듣고 알맞은 대답 고르기", true) {
                pick = Some(LessonKind::Dialogue);
            }
            ui.add_space(4.0);
            ui.label(RichText::new("상황별 대화 · 처음부터 끝까지, 내 차례마다 알맞은 말 고르기").font(font(13.0)).color(muted()));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for n in (0..scenes.len()).filter(|&n| scenes[n].unit.is_none()) {
                    if Self::scene_chip(ui, scenes[n].title, locks[n]) {
                        pick = Some(LessonKind::Scene { n });
                    }
                }
            });
            ui.add_space(6.0);
            let by_unit: Vec<usize> = (0..scenes.len()).filter(|&n| scenes[n].unit.is_some()).collect();
            egui::CollapsingHeader::new(RichText::new(format!("단원별 실전 대화 · {}개", by_unit.len())).font(bold(15.0))).id_salt("unit_scenes").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for &n in &by_unit {
                        let label = format!("{}. {}", scenes[n].unit.unwrap_or(0) + 1, scenes[n].title);
                        if Self::scene_chip(ui, &label, locks[n]) {
                            pick = Some(LessonKind::Scene { n });
                        }
                    }
                });
            });
        });
        ui.add_space(12.0);
        // confusables
        section(ui, "헷갈리는 말");
        rows(ui, &[(LessonKind::Confusables, "헷갈리는 말 퀴즈", "춥다 หนาว와 차갑다 เย็น처럼 상황 보고 고르기 · 설명은 단어장에".to_string())], &mut pick);
        pick
    }

    // ------------------------------------------------------------ words tab

    fn words_tab(&mut self, ui: &mut Ui, now: f64) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 680.0f32.min(full - 48.0);
            let pad = ((full - col_w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    let learned = self.p.words_learned();
                    let total: usize = UNITS.iter().map(|u| u.words.len()).sum();
                    let sub = match self.words_mode {
                        0 => format!("배운 단어 {} / {}개 · 레슨을 끝내면 단어가 열려요", learned, total),
                        1 => "단원별 문장을 눌러 들어 보세요. 아직 배우지 않은 단원도 볼 수 있어요".to_string(),
                        _ => "한국어로는 같아 보여도 태국어로는 다르게 쓰는 말이에요".to_string(),
                    };
                    Self::page_header(ui, "단어장", &sub);
                    // words / phrasebook switch
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let bw = (col_w - 16.0) / 3.0;
                        for (m, label) in [(0u8, "단어"), (1, "여행 회화"), (2, "헷갈리는 말")] {
                            let r = if self.words_mode == m { button3d(ui, label, vec2(bw, 48.0), PRIMARY, true) } else { outline_button(ui, label, vec2(bw, 48.0), fg()) };
                            if r.clicked() {
                                self.words_mode = m;
                            }
                        }
                    });
                    ui.add_space(14.0);
                    if self.words_mode == 2 {
                        self.confusables(ui, col_w, now);
                    } else if self.words_mode == 1 {
                        self.phrasebook(ui, col_w);
                    } else {
                        self.word_list(ui, col_w, now);
                    }
                });
            });
        });
    }

    /// Small filter chip; returns true when tapped.
    fn chip(ui: &mut Ui, label: &str, on: bool) -> bool {
        let g = ui.painter().layout_no_wrap(label.to_string(), if on { bold(14.0) } else { font(14.0) }, fg());
        let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 24.0).max(40.0), 36.0), Sense::click());
        let p = ui.painter();
        let rr = CornerRadius::same(10);
        if on {
            p.rect_filled(r, rr, primary_soft());
            p.rect_stroke(r, rr, Stroke::new(1.5, PRIMARY), StrokeKind::Inside);
        } else {
            p.rect_filled(r, rr, if resp.hovered() { hover() } else { surface() });
            p.rect_stroke(r, rr, Stroke::new(1.2, border()), StrokeKind::Inside);
        }
        let c = if on { ink(PRIMARY, 0.8) } else { fg() };
        p.text(r.center(), Align2::CENTER_CENTER, label, if on { bold(14.0) } else { font(14.0) }, c);
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// A scene chip; a locked one (Google Play build before purchase) is greyed with a small lock.
    fn scene_chip(ui: &mut Ui, label: &str, locked: bool) -> bool {
        let g = ui.painter().layout_no_wrap(label.to_string(), font(14.0), fg());
        let extra = if locked { 22.0 } else { 0.0 };
        let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 24.0 + extra).max(40.0), 36.0), Sense::click());
        let p = ui.painter();
        let rr = CornerRadius::same(10);
        p.rect_filled(r, rr, if resp.hovered() { hover() } else { surface() });
        p.rect_stroke(r, rr, Stroke::new(1.2, border()), StrokeKind::Inside);
        let tc = if locked { faint() } else { fg() };
        p.text(Pos2::new(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, label, font(14.0), tc);
        if locked {
            paint_lock(p, Pos2::new(r.right() - 16.0, r.center().y), 13.0, faint());
        }
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn word_list(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
        // filters (chips, not a text box: a phone keyboard cannot type into this app)
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let n_star = self.p.starred.len();
            for (f, label) in [(0u8, "전체".to_string()), (1, format!("별표 {}", n_star)), (2, "약한 단어".to_string())] {
                if Self::chip(ui, &label, self.word_filter == f) {
                    self.word_filter = f;
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("뜻의 첫 글자로 찾기").font(font(14.0)).color(muted()));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (k, c) in INITIALS.iter().enumerate() {
                let on = self.word_initial == Some(k);
                if Self::chip(ui, &c.to_string(), on) {
                    self.word_initial = if on { None } else { Some(k) };
                }
            }
        });
        ui.add_space(14.0);

        let t = today();
        let matches = |p: &Progress, u: usize, i: usize, filter: u8, initial: Option<usize>| -> bool {
            if !p.word_learned(u, i) {
                return false;
            }
            let ok = match filter {
                1 => p.starred.contains(&wkey(u, i)),
                2 => p.stat(u, i).map(|s| s.level <= 1 || s.due <= t).unwrap_or(true),
                _ => true,
            };
            ok && initial.map(|k| korean_initial(UNITS[u].words[i].ko) == Some(k)).unwrap_or(true)
        };
        if self.word_filter == 0 && self.word_initial.is_none() {
            // every unit, in course order
            for (u, unit) in UNITS.iter().enumerate() {
                let color = rgb(unit.color);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(4), color);
                    ui.label(RichText::new(format!("단원 {} · {}", u + 1, unit.title)).font(bold(20.0)));
                });
                ui.add_space(4.0);
                card_frame().inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                    ui.set_width(col_w - 20.0);
                    for i in 0..unit.words.len() {
                        self.word_row(ui, col_w, u, i, i > 0, false);
                    }
                });
                ui.add_space(18.0);
            }
            return;
        }
        // filtered: one flat list
        let list: Vec<(usize, usize)> = UNITS
            .iter()
            .enumerate()
            .flat_map(|(u, unit)| (0..unit.words.len()).map(move |i| (u, i)))
            .filter(|&(u, i)| matches(&self.p, u, i, self.word_filter, self.word_initial))
            .collect();
        if self.word_filter == 1 && !list.is_empty() {
            if button3d(ui, &format!("별표 단어 복습 ({})", list.len()), vec2(col_w.min(360.0), 48.0), PRIMARY, true).clicked() {
                // weakest first, like the usual review
                let order = self.p.review_order();
                let mut f = list.clone();
                f.sort_by_key(|w| order.iter().position(|o| o == w).unwrap_or(usize::MAX));
                self.practice_focus = Some(f);
                self.start(LessonKind::Practice, now);
            }
            ui.add_space(12.0);
        }
        if list.is_empty() {
            let msg = match (self.word_filter, self.word_initial) {
                (1, None) => "아직 별표한 단어가 없어요. 단어 옆의 별을 누르면 여기에 모여요",
                (2, None) => "약한 단어가 없어요",
                _ => "배운 단어 중에 맞는 단어가 없어요",
            };
            ui.label(RichText::new(msg).font(font(15.0)).color(muted()));
            return;
        }
        card_frame().inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_width(col_w - 20.0);
            for (k, &(u, i)) in list.iter().enumerate() {
                self.word_row(ui, col_w, u, i, k > 0, true);
            }
        });
        ui.add_space(18.0);
    }

    /// One word in the word list: Thai, pronunciation, meaning, memory bars, star and speaker.
    fn word_row(&mut self, ui: &mut Ui, col_w: f32, u: usize, i: usize, line: bool, show_unit: bool) {
        let wd = &UNITS[u].words[i];
        let known = self.p.word_learned(u, i);
        // on a phone the row needs three lines, or the meaning runs under the buttons
        let narrow = col_w < 560.0;
        let (rect, _) = ui.allocate_exact_size(vec2(col_w - 20.0, if narrow { 82.0 } else { 48.0 }), Sense::hover());
        let p = ui.painter();
        if line {
            p.line_segment([rect.left_top() + vec2(10.0, 0.0), rect.right_top() - vec2(10.0, 0.0)], Stroke::new(1.0, border()));
        }
        let y = rect.center().y;
        if !known {
            p.text(Pos2::new(rect.left() + 14.0, y), Align2::LEFT_CENTER, wd.th, bold(22.0), faint());
            p.text(Pos2::new(rect.left() + if narrow { 150.0 } else { 190.0 }, y), Align2::LEFT_CENTER, "? ? ?", font(15.0), faint());
            paint_lock(p, Pos2::new(rect.right() - 28.0, y), 20.0, faint());
            return;
        }
        let meaning = if show_unit { format!("{}  · 단원 {}", wd.ko, u + 1) } else { wd.ko.to_string() };
        if narrow {
            p.text(Pos2::new(rect.left() + 14.0, y - 26.0), Align2::LEFT_CENTER, wd.th, bold(22.0), fg());
            paint_pron(p, Pos2::new(rect.left() + 14.0, y + 1.0), false, wd.pron, &crate::data::tone_marks(wd.tone), 14.0);
            p.text(Pos2::new(rect.left() + 14.0, y + 25.0), Align2::LEFT_CENTER, meaning, font(15.0), fg());
        } else {
            p.text(Pos2::new(rect.left() + 14.0, y), Align2::LEFT_CENTER, wd.th, bold(22.0), fg());
            paint_pron(p, Pos2::new(rect.left() + 180.0, y), false, wd.pron, &crate::data::tone_marks(wd.tone), 15.0);
            p.text(Pos2::new(rect.left() + 330.0, y), Align2::LEFT_CENTER, meaning, font(15.0), fg());
        }
        // memory strength: 4 bars
        let (bars_x, bars_y) = if narrow { (rect.right() - 76.0, y + 22.0) } else { (rect.right() - 92.0, y + 9.0) };
        let level = self.p.stat(u, i).map(|s| s.level).unwrap_or(0);
        let bars = ((level as usize) + 1).min(4);
        for b in 0..4 {
            let bx = bars_x + b as f32 * 9.0;
            let bh = 6.0 + b as f32 * 4.0;
            let r = Rect::from_min_max(Pos2::new(bx, bars_y - bh), Pos2::new(bx + 6.0, bars_y));
            p.rect_filled(r, CornerRadius::same(2), if b < bars { GOLD } else { locked() });
        }
        // star
        let key = wkey(u, i);
        let starred = self.p.starred.contains(&key);
        let st = if narrow { Rect::from_center_size(Pos2::new(rect.right() - 76.0, y - 18.0), vec2(44.0, 40.0)) } else { Rect::from_center_size(Pos2::new(rect.right() - 128.0, y), vec2(44.0, 44.0)) };
        let resp = ui.interact(st, ui.scope_id().with(("star", u, i)), Sense::click());
        let p = ui.painter();
        if starred {
            paint_star(p, st.center(), 11.0, GOLD);
        } else {
            let mut pts = Vec::new();
            for k in 0..10 {
                let a = std::f32::consts::PI * (k as f32) / 5.0 - std::f32::consts::FRAC_PI_2;
                let r = if k % 2 == 0 { 11.0 } else { 4.6 };
                pts.push(st.center() + vec2(a.cos() * r, a.sin() * r));
            }
            pts.push(pts[0]);
            p.add(egui::Shape::line(pts, Stroke::new(1.6, if resp.hovered() { muted() } else { faint() })));
        }
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            if starred {
                self.p.starred.retain(|k| k != &key);
            } else {
                self.p.starred.push(key);
            }
        }
        // speaker
        let sp = Rect::from_center_size(Pos2::new(rect.right() - 28.0, y), vec2(44.0, 44.0));
        let resp = ui.interact(sp, ui.scope_id().with(("w", u, i)), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(sp, CornerRadius::same(10), lighten(PRIMARY, 0.88));
        }
        paint_speaker(p, sp.center(), 22.0, PRIMARY);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.audio.speak(wd.th, false);
        }
    }

    /// Words Koreans mix up: when to use which, with an example, and a quiz.
    fn confusables(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
        if button3d(ui, "퀴즈로 연습하기 (10문제)", vec2(col_w.min(360.0), 48.0), PRIMARY, true).clicked() {
            self.start(LessonKind::Confusables, now);
        }
        ui.add_space(12.0);
        for (title, words) in crate::data::CONFUSABLES {
            ui.label(RichText::new(*title).font(bold(17.0)));
            ui.add_space(2.0);
            card_frame().inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(col_w - 26.0);
                for (k, (th, when, example)) in words.iter().enumerate() {
                    if k > 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(col_w - 26.0, 9.0), Sense::hover());
                        ui.painter().line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, border()));
                    }
                    let (pron, tone) = crate::lesson::token_info(th);
                    ui.horizontal_top(|ui| {
                        if speaker_button(ui, 40.0, PRIMARY).clicked() {
                            self.audio.speak(th, false);
                        }
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.set_width(col_w - 26.0 - 52.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(*th).font(bold(21.0)));
                                ui.label(RichText::new(pron).font(font(14.0)).color(muted()));
                                ui.label(RichText::new(crate::data::tone_marks(tone)).font(bold(14.0)).color(TONE));
                            });
                            ui.add(egui::Label::new(RichText::new(*when).font(font(15.0))).wrap());
                            ui.add(egui::Label::new(RichText::new(*example).font(font(14.0)).color(muted())).wrap());
                        });
                    });
                }
            });
            ui.add_space(14.0);
        }
    }

    /// Travel phrasebook: every unit's sentences, grouped by situation, to look up and play.
    fn phrasebook(&mut self, ui: &mut Ui, col_w: f32) {
        let female = self.p.female();
        for (u, unit) in UNITS.iter().enumerate() {
            let locked = self.paywall_locks(u);
            let head = format!("{} · 문장 {}", unit.title, unit.sentences.len());
            egui::CollapsingHeader::new(RichText::new(head).font(bold(17.0))).id_salt(("phrase", u)).show(ui, |ui| {
                ui.set_width(col_w - 30.0);
                if locked {
                    ui.label(RichText::new("이 단원은 전체 단원을 열면 볼 수 있어요").font(font(14.0)).color(muted()));
                    if outline_button(ui, "전체 단원 열기", vec2(200.0, 44.0), PRIMARY).clicked() {
                        self.show_paywall = true;
                    }
                    return;
                }
                for (si, s) in unit.sentences.iter().enumerate() {
                    let th = crate::lesson::sentence_thai(s, female);
                    let pron = crate::lesson::sentence_pron(s, female);
                    if si > 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(col_w - 30.0, 9.0), Sense::hover());
                        ui.painter().line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, border()));
                    }
                    ui.horizontal(|ui| {
                        if speaker_button(ui, 40.0, PRIMARY).clicked() {
                            self.audio.speak(&th, false);
                        }
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.set_width(col_w - 30.0 - 52.0);
                            ui.add(egui::Label::new(RichText::new(s.korean()).font(bold(16.0))).wrap());
                            ui.add(egui::Label::new(RichText::new(&th).font(bold(19.0)).color(fg())).wrap());
                            ui.add(egui::Label::new(RichText::new(&pron).font(font(14.0)).color(muted())).wrap());
                        });
                    });
                }
            });
        }
    }

    // ------------------------------------------------------------ profile tab

    fn profile_tab(&mut self, ui: &mut Ui, now: f64) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 640.0f32.min(full - 48.0);
            let pad = ((full - col_w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.add_space(24.0);
                    // header
                    let (rect, _) = ui.allocate_exact_size(vec2(col_w, 150.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(18), primary_soft());
                    // a narrow phone gets a smaller elephant so the two lines of text fit beside it
                    let narrow = col_w < 420.0;
                    let (mx, ms, tx) = if narrow { (58.0, 32.0, 112.0) } else { (90.0, 44.0, 170.0) };
                    paint_mascot(p, Pos2::new(rect.left() + mx, rect.center().y - 4.0), ms, true);
                    p.text(Pos2::new(rect.left() + tx, rect.center().y - 20.0), Align2::LEFT_CENTER, "나의 태국어", bold(if narrow { 22.0 } else { 28.0 }), ink(PRIMARY, 0.75));
                    let lvl = 1 + self.p.xp_total / 100;
                    let line = format!("레벨 {} · 최고 연속 기록 {}일", lvl, self.p.best_streak);
                    let g = p.layout(line, font(if narrow { 14.0 } else { 15.0 }), ink(PRIMARY, 0.7), rect.right() - rect.left() - tx - 14.0);
                    p.galley(Pos2::new(rect.left() + tx, rect.center().y + 4.0), g, ink(PRIMARY, 0.7));
                    ui.add_space(18.0);
                    ui.label(RichText::new("통계").font(bold(20.0)));
                    let stats = [
                        ("연속 학습", format!("{}일", self.p.streak_now()), ORANGE, 0),
                        ("총 XP", format!("{}", self.p.xp_total), GOLD, 1),
                        ("완료한 레슨", format!("{}", self.p.lessons_done), PRIMARY, 2),
                        ("배운 단어", format!("{}", self.p.words_learned()), BLUE, 3),
                    ];
                    let cw = (col_w - 12.0) / 2.0;
                    for pair in stats.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for (label, value, c, icon) in pair {
                                let (r, _) = ui.allocate_exact_size(vec2(cw, 76.0), Sense::hover());
                                let p = ui.painter();
                                p.rect_filled(r, CornerRadius::same(14), surface());
                                p.rect_stroke(r, CornerRadius::same(14), Stroke::new(2.0, border()), StrokeKind::Inside);
                                let ic = Pos2::new(r.left() + 34.0, r.center().y);
                                match icon {
                                    0 => paint_flame(p, ic, 30.0, *c),
                                    1 => paint_bolt(p, ic, 30.0, *c),
                                    2 => paint_check(p, ic, 26.0, *c, 6.0),
                                    _ => {
                                        p.text(ic, Align2::CENTER_CENTER, "ก", bold(28.0), *c);
                                    }
                                }
                                p.text(Pos2::new(r.left() + 64.0, r.center().y - 11.0), Align2::LEFT_CENTER, value, bold(20.0), fg());
                                p.text(Pos2::new(r.left() + 64.0, r.center().y + 14.0), Align2::LEFT_CENTER, *label, font(14.0), muted());
                            }
                        });
                        ui.add_space(4.0);
                    }
                    ui.add_space(14.0);
                    // weekly chart
                    ui.label(RichText::new("이번 주 XP").font(bold(20.0)));
                    card_frame().show(ui, |ui| {
                        ui.set_width(col_w - 40.0);
                        let (r, _) = ui.allocate_exact_size(vec2(col_w - 40.0, 160.0), Sense::hover());
                        let p = ui.painter();
                        let t = today();
                        let vals: Vec<u32> = (0..7).map(|k| *self.p.xp_by_day.get(&(t - 6 + k)).unwrap_or(&0)).collect();
                        let maxv = vals.iter().copied().max().unwrap_or(0).max(self.p.daily_goal) as f32;
                        let bw = r.width() / 7.0;
                        let names = ["월", "화", "수", "목", "금", "토", "일"];
                        let base_wd = chrono::Local::now().date_naive().weekday().num_days_from_monday() as i32;
                        let gy = r.bottom() - 24.0 - (self.p.daily_goal as f32 / maxv) * (r.height() - 50.0);
                        p.line_segment([Pos2::new(r.left(), gy), Pos2::new(r.right(), gy)], Stroke::new(1.5, lighten(GOLD, 0.4)));
                        p.text(Pos2::new(r.right(), gy - 4.0), Align2::RIGHT_BOTTOM, "목표", font(12.0), Color32::from_rgb(220, 160, 0));
                        for (k, v) in vals.iter().enumerate() {
                            let x = r.left() + bw * (k as f32 + 0.5);
                            let h = (*v as f32 / maxv) * (r.height() - 50.0);
                            let bar = Rect::from_min_max(Pos2::new(x - bw * 0.25, r.bottom() - 24.0 - h.max(4.0)), Pos2::new(x + bw * 0.25, r.bottom() - 24.0));
                            p.rect_filled(bar, CornerRadius::same(6), if k == 6 { PRIMARY } else { lighten(PRIMARY, 0.45) });
                            if *v > 0 {
                                p.text(bar.center_top() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, v.to_string(), bold(12.0), fg());
                            }
                            let wd = (base_wd - 6 + k as i32).rem_euclid(7) as usize;
                            p.text(Pos2::new(x, r.bottom() - 8.0), Align2::CENTER_CENTER, names[wd], if k == 6 { bold(14.0) } else { font(14.0) }, if k == 6 { fg() } else { muted() });
                        }
                    });
                    ui.add_space(14.0);
                    self.calendar_card(ui, col_w);
                    ui.add_space(14.0);
                    self.unit_memory_card(ui, col_w);
                    ui.add_space(14.0);
                    self.tone_card_profile(ui, col_w, now);
                    ui.add_space(14.0);
                    // daily goal
                    ui.label(RichText::new("하루 목표").font(bold(20.0)));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let bw = (col_w - 30.0) / 4.0;
                        for (g, label) in [(10, "가볍게"), (20, "보통"), (30, "열심히"), (50, "집중")] {
                            let txt = if col_w < 560.0 { format!("{}XP", g) } else { format!("{} · {}XP", label, g) };
                            let r = if self.p.daily_goal == g {
                                button3d(ui, &txt, vec2(bw, 48.0), ORANGE, true)
                            } else {
                                outline_button(ui, &txt, vec2(bw, 48.0), fg())
                            };
                            if r.clicked() {
                                self.p.daily_goal = g;
                            }
                        }
                    });
                    ui.add_space(14.0);
                    // achievements
                    ui.label(RichText::new("업적").font(bold(20.0)));
                    let unit1 = self.p.done[0] as u32;
                    let ach = [
                        ("첫걸음", "레슨 1개 끝내기", self.p.lessons_done.min(1), 1, PRIMARY),
                        ("불꽃 시작", "3일 연속 학습하기", self.p.best_streak.min(3), 3, ORANGE),
                        ("단어 수집가", "단어 30개 배우기", (self.p.words_learned() as u32).min(30), 30, BLUE),
                        ("XP 사냥꾼", "XP 200 모으기", self.p.xp_total.min(200), 200, GOLD),
                        ("완벽주의자", "실수 없이 레슨 3개 끝내기", self.p.perfect_lessons.min(3), 3, Color32::from_rgb(140, 100, 230)),
                        ("첫 단원 정복", "단원 1의 모든 레슨 끝내기", unit1.min(5), 5, GREEN),
                    ];
                    card_frame().inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.set_width(col_w - 30.0);
                        for (i, (name, desc, have, need, c)) in ach.iter().enumerate() {
                            let compact_ach = col_w < 560.0;
                            let (r, _) = ui.allocate_exact_size(vec2(col_w - 30.0, if compact_ach { 92.0 } else { 68.0 }), Sense::hover());
                            let p = ui.painter();
                            if i > 0 {
                                p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, border()));
                            }
                            let done = have >= need;
                            let badge = Rect::from_center_size(Pos2::new(r.left() + 30.0, r.center().y), vec2(48.0, 50.0));
                            p.rect_filled(badge, CornerRadius::same(14), if done { *c } else { hover() });
                            paint_star(p, badge.center(), 14.0, if done { WHITE } else { faint() });
                            p.text(Pos2::new(r.left() + 68.0, r.center().y - 14.0), Align2::LEFT_CENTER, *name, bold(15.0), fg());
                            p.text(Pos2::new(r.left() + 68.0, r.center().y + 6.0), Align2::LEFT_CENTER, *desc, font(14.0), muted());
                            let bar = if compact_ach {
                                Rect::from_min_size(Pos2::new(r.left() + 68.0, r.center().y + 20.0), vec2(r.width() - 68.0 - 64.0, 12.0))
                            } else {
                                Rect::from_min_size(Pos2::new(r.right() - 190.0, r.center().y - 7.0), vec2(130.0, 14.0))
                            };
                            progress_bar(p, bar, *have as f32 / *need as f32, *c);
                            p.text(Pos2::new(r.right() - 8.0, if compact_ach { r.center().y + 26.0 } else { r.center().y }), Align2::RIGHT_CENTER, format!("{}/{}", have, need), bold(14.0), muted());
                        }
                    });
                    ui.add_space(14.0);
                    ui.label(RichText::new("설정").font(bold(20.0)));
                    ui.label(RichText::new("말투 (문장 끝과 '나'를 어떻게 말할지)").font(font(14.0)).color(muted()));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let bw = (col_w - 10.0) / 2.0;
                        for (g, label) in if col_w < 560.0 { [(1u8, "남성 · ครับ"), (2, "여성 · ค่ะ")] } else { [(1u8, "남성 말투 · ครับ 크랍 / ผม 폼"), (2, "여성 말투 · ค่ะ 카 / ฉัน 찬")] } {
                            let r = if self.p.gender == g {
                                button3d(ui, label, vec2(bw, 48.0), PRIMARY, true)
                            } else {
                                outline_button(ui, label, vec2(bw, 48.0), fg())
                            };
                            if r.clicked() {
                                self.p.gender = g;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("단계 건너뛰기 (앞 단계를 모두 끝낸 것으로 해요)").font(font(14.0)).color(muted()));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let bw = (col_w - 10.0) / 2.0;
                        for (start, label) in [(crate::data::LEVELS[1].0, "초급부터"), (crate::data::LEVELS[2].0, "중급부터")] {
                            let reached = self.p.done.iter().take(start).all(|d| *d as usize == LESSONS_PER_UNIT);
                            let r = if reached { outline_button(ui, &format!("{} (완료)", label), vec2(bw, 46.0), muted()) } else { outline_button(ui, label, vec2(bw, 46.0), fg()) };
                            if r.clicked() && !reached {
                                self.p.skip_to(start);
                                self.save_now = true;
                                // show where the learner landed: the path, scrolled to the new current lesson
                                self.tab = Tab::Learn;
                                self.scroll_to_current = true;
                                self.toast(&format!("{} 과정(단원 {})부터 시작해요", label.trim_end_matches("부터"), start + 1), now);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    if outline_button(ui, "실력 테스트로 정하기 (12문제)", vec2(col_w, 46.0), PRIMARY).clicked() {
                        self.start(LessonKind::Placement, now);
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("화면 밝기").font(font(14.0)).color(muted()));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let bw = (col_w - 20.0) / 3.0;
                        for (t, label) in if col_w < 560.0 { [(0u8, "자동"), (1, "라이트"), (2, "다크")] } else { [(0u8, "컴퓨터 설정 따르기"), (1, "라이트 모드"), (2, "다크 모드")] } {
                            let r = if self.p.theme == t {
                                button3d(ui, label, vec2(bw, 48.0), Color32::from_rgb(140, 100, 230), true)
                            } else {
                                outline_button(ui, label, vec2(bw, 48.0), fg())
                            };
                            if r.clicked() {
                                self.p.theme = t;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    // reset
                    if !self.confirm_reset {
                        if outline_button(ui, "학습 기록 초기화", vec2(200.0, 46.0), RED).clicked() {
                            self.confirm_reset = true;
                        }
                    } else {
                        ui.label(RichText::new("모든 진도와 XP가 지워져요. 정말 초기화할까요?").font(font(15.0)).color(RED));
                        ui.horizontal(|ui| {
                            if button3d(ui, "초기화", vec2(140.0, 46.0), RED, true).clicked() {
                                let muted = self.p.muted;
                                self.p = Progress::default();
                                self.p.muted = muted;
                                self.confirm_reset = false;
                                self.toast("학습 기록을 초기화했어요", now);
                            }
                            if outline_button(ui, "취소", vec2(140.0, 46.0), fg()).clicked() {
                                self.confirm_reset = false;
                            }
                        });
                    }
                    ui.add_space(14.0);
                    self.about_sections(ui, col_w, now);
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("앱").font(bold(20.0)));
                        ui.label(RichText::new(format!("버전 {}", APP_VERSION)).font(font(14.0)).color(muted()));
                    });
                    // iPhone apps do not close themselves (Apple's rules): no quit button there.
                    if cfg!(target_os = "ios") {
                    } else if !self.confirm_exit {
                        if button3d(ui, "앱 종료하기", vec2(col_w.min(320.0), 50.0), RED, true).clicked() {
                            self.confirm_exit = true;
                        }
                    } else {
                        ui.label(RichText::new("앱을 종료할까요? 진도는 자동으로 저장돼요.").font(font(15.0)).color(muted()));
                        ui.horizontal(|ui| {
                            if button3d(ui, "종료", vec2(140.0, 46.0), RED, true).clicked() {
                                self.quit_app(ui.ctx());
                            }
                            if outline_button(ui, "취소", vec2(140.0, 46.0), fg()).clicked() {
                                self.confirm_exit = false;
                            }
                        });
                    }
                    ui.add_space(40.0);
                });
            });
        });
    }

    /// The last five weeks (Sunday to Saturday, ending this week): the days studied are filled in.
    fn calendar_card(&self, ui: &mut Ui, col_w: f32) {
        let today_d = chrono::Local::now().date_naive();
        let t = today_d.num_days_from_ce();
        let end = t + (6 - today_d.weekday().num_days_from_sunday() as i32); // this Saturday
        let start = end - 34;
        let studied = (start..=t).filter(|d| self.p.xp_by_day.get(d).copied().unwrap_or(0) > 0).count();
        ui.horizontal(|ui| {
            ui.label(RichText::new("최근 5주 학습").font(bold(20.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{}일 공부했어요", studied)).font(font(14.0)).color(muted()));
            });
        });
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            let w = col_w - 40.0;
            let cell = w / 7.0;
            let ch = cell.min(44.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, 24.0 + 5.0 * ch), Sense::hover());
            let p = ui.painter();
            for (k, n) in ["일", "월", "화", "수", "목", "금", "토"].iter().enumerate() {
                p.text(Pos2::new(r.left() + cell * (k as f32 + 0.5), r.top() + 10.0), Align2::CENTER_CENTER, *n, font(12.0), muted());
            }
            for idx in 0..35 {
                let day = start + idx;
                let (col, row) = ((idx % 7) as f32, (idx / 7) as f32);
                let c = Pos2::new(r.left() + cell * (col + 0.5), r.top() + 24.0 + ch * (row + 0.5));
                let date = chrono::NaiveDate::from_num_days_from_ce_opt(day);
                let label = date.map(|d| if d.day() == 1 { format!("{}/1", d.month()) } else { d.day().to_string() }).unwrap_or_default();
                let xp = self.p.xp_by_day.get(&day).copied().unwrap_or(0);
                let rad = (ch * 0.4).min(17.0);
                if xp > 0 {
                    p.circle_filled(c, rad, if xp >= self.p.daily_goal { PRIMARY } else { lighten(PRIMARY, 0.6) });
                }
                if day == t {
                    p.circle_stroke(c, rad + 2.0, Stroke::new(2.0, fg()));
                }
                let tc = if day > t { faint() } else if xp >= self.p.daily_goal { WHITE } else if xp > 0 { ink(PRIMARY, 0.8) } else { muted() };
                p.text(c, Align2::CENTER_CENTER, label, font(if day > t { 12.0 } else { 13.0 }), tc);
            }
        });
        ui.label(RichText::new("진한 동그라미는 하루 목표를 채운 날이에요").font(font(12.0)).color(muted()));
    }

    /// How well the words of each started unit are remembered (average memory level of its learned words).
    fn unit_memory_card(&self, ui: &mut Ui, col_w: f32) {
        let rows: Vec<(usize, f32, usize)> = UNITS
            .iter()
            .enumerate()
            .filter_map(|(u, unit)| {
                let learned: Vec<usize> = (0..unit.words.len()).filter(|&i| self.p.word_learned(u, i)).collect();
                if learned.is_empty() {
                    return None;
                }
                let max = (INTERVALS.len() - 1) as f32;
                let sum: f32 = learned.iter().map(|&i| self.p.stat(u, i).map(|s| s.level as f32).unwrap_or(0.0) / max).sum();
                Some((u, sum / learned.len() as f32, learned.len()))
            })
            .collect();
        ui.label(RichText::new("단원별 기억").font(bold(20.0)));
        if rows.is_empty() {
            ui.label(RichText::new("레슨을 끝내면 단원마다 단어를 얼마나 기억하는지 보여 드려요").font(font(14.0)).color(muted()));
            return;
        }
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            let w = col_w - 40.0;
            for (u, frac, n) in rows {
                let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                let p = ui.painter();
                let name_w = (w * 0.42).min(200.0);
                let g = p.layout(format!("{}. {}", u + 1, UNITS[u].title), font(14.0), fg(), name_w - 6.0);
                p.galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, fg());
                let bar = Rect::from_min_max(Pos2::new(r.left() + name_w, r.center().y - 5.0), Pos2::new(r.right() - 64.0, r.center().y + 5.0));
                let c = if frac >= 0.5 { GREEN } else if frac >= 0.2 { PRIMARY } else { ORANGE };
                progress_bar(p, bar, frac.max(0.03), c);
                p.text(Pos2::new(r.right(), r.center().y), Align2::RIGHT_CENTER, format!("{}% · {}개", (frac * 100.0).round(), n), font(12.0), muted());
            }
        });
        ui.label(RichText::new("복습할 때마다 맞히면 올라가요. 오래 안 보면 다시 나와요").font(font(12.0)).color(muted()));
    }

    /// Right answers per tone in tone questions, and a shortcut to practise the weakest.
    fn tone_card_profile(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
        ui.label(RichText::new("성조별 정답률").font(bold(20.0)));
        let total: u32 = self.p.tone_stats.values().map(|(a, b)| a + b).sum();
        if total < 5 {
            ui.label(RichText::new("성조 문제를 몇 번 더 풀면 어떤 성조를 자주 틀리는지 알려 드려요").font(font(14.0)).color(muted()));
            return;
        }
        let mut weakest: Option<(&str, f32)> = None;
        card_frame().show(ui, |ui| {
            ui.set_width(col_w - 40.0);
            let w = col_w - 40.0;
            for t in crate::data::TONES {
                let (right, wrong) = self.p.tone_stats.get(t.name).copied().unwrap_or((0, 0));
                let n = right + wrong;
                let frac = if n > 0 { right as f32 / n as f32 } else { 0.0 };
                if n >= 3 && weakest.map(|w| frac < w.1).unwrap_or(true) {
                    weakest = Some((t.name, frac));
                }
                let (r, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
                let p = ui.painter();
                p.text(Pos2::new(r.left(), r.center().y), Align2::LEFT_CENTER, format!("{} {}", t.mark, t.name), bold(15.0), fg());
                let bar = Rect::from_min_max(Pos2::new(r.left() + 84.0, r.center().y - 5.0), Pos2::new(r.right() - 64.0, r.center().y + 5.0));
                progress_bar(p, bar, frac.max(0.03), if n == 0 { locked() } else if frac >= 0.8 { GREEN } else { TONE });
                let label = if n == 0 { "-".to_string() } else { format!("{}% · {}번", (frac * 100.0).round(), n) };
                p.text(Pos2::new(r.right(), r.center().y), Align2::RIGHT_CENTER, label, font(12.0), muted());
            }
        });
        if let Some((name, frac)) = weakest.filter(|w| w.1 < 0.8) {
            ui.label(RichText::new(format!("{}을(를) 자주 틀려요 ({}%). 귀로 구별하는 연습을 해 볼까요?", name, (frac * 100.0).round())).font(font(14.0)).color(muted()));
            if outline_button(ui, "성조 듣기 훈련 하기", vec2(col_w.min(320.0), 46.0), PRIMARY).clicked() {
                self.start(LessonKind::ToneEar, now);
            }
        }
    }

    /// Close the app (progress is saved on the way out).
    fn quit_app(&mut self, ctx: &egui::Context) {
        self.p.muted = self.audio.muted;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        // Phones: closing the window does not end the app by itself, so end it
        // a moment later, after the progress has been written.
        #[cfg(target_os = "android")]
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(900));
            std::process::exit(0);
        });
    }
}

// ---------------------------------------------------------------- welcome (first run)

impl App {
    fn choice_box(ui: &mut Ui, size: Vec2, selected: bool, title: &str, line1: &str, line2: &str, accent: Color32) -> bool {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let p = ui.painter();
        let (fill, border) = if selected { (lighten(accent, 0.86), accent) } else if resp.hovered() { (hover(), border()) } else { (surface(), border()) };
        let face = Rect::from_min_max(rect.min, rect.max - vec2(0.0, 4.0));
        soft_shadow(p, face, CornerRadius::same(16), if selected { 1.0 } else { 0.6 });
        p.rect_filled(face, CornerRadius::same(16), fill);
        p.rect_stroke(face, CornerRadius::same(16), Stroke::new(2.0, border), StrokeKind::Inside);
        p.text(face.left_top() + vec2(20.0, 18.0), Align2::LEFT_TOP, title, bold(20.0), if selected { ink(accent, 0.8) } else { fg() });
        p.text(face.left_top() + vec2(20.0, 52.0), Align2::LEFT_TOP, line1, bold(17.0), fg());
        p.text(face.left_top() + vec2(20.0, 82.0), Align2::LEFT_TOP, line2, font(14.0), muted());
        if selected {
            let c = face.right_top() + vec2(-26.0, 26.0);
            p.circle_filled(c, 13.0, accent);
            paint_check(p, c, 16.0, WHITE, 3.5);
        }
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn welcome_screen(&mut self, ui: &mut Ui) {
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(surface())).show(ui, |ui| {
            let r = ui.max_rect();
            let w = 640.0f32.min(r.width() - 60.0);
            let area = Rect::from_min_max(Pos2::new(r.center().x - w / 2.0, r.top() + 20.0), Pos2::new(r.center().x + w / 2.0, r.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (mr, _) = ui.allocate_exact_size(vec2(120.0, 110.0), Sense::hover());
                        paint_mascot(ui.painter(), mr.center(), 38.0, true);
                        ui.vertical(|ui| {
                            ui.add_space(22.0);
                            ui.label(RichText::new("사왓디에 오신 걸 환영해요").font(bold(28.0)).color(PRIMARY));
                            ui.label(RichText::new("시작하기 전에 말투와 단계를 골라 주세요.").font(font(15.0)).color(muted()));
                        });
                    });
                    ui.add_space(18.0);
                    ui.label(RichText::new("1. 어떤 말투로 배울까요?").font(bold(20.0)));
                    ui.label(RichText::new("태국어는 말하는 사람의 성별에 따라 문장 끝과 '나'가 달라져요.").font(font(14.0)).color(muted()));
                    ui.add_space(4.0);
                    let bw = (w - 12.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if Self::choice_box(ui, vec2(bw, 116.0), self.welcome_gender == 1, "남성 말투", "ครับ 크랍 · ผม 폼", "สวัสดีครับ (싸왓디 크랍)", BLUE) {
                            self.welcome_gender = 1;
                        }
                        if Self::choice_box(ui, vec2(bw, 116.0), self.welcome_gender == 2, "여성 말투", "ค่ะ 카 · ฉัน 찬", "สวัสดีค่ะ (싸왓디 카)", Color32::from_rgb(235, 90, 150)) {
                            self.welcome_gender = 2;
                        }
                    });
                    ui.add_space(18.0);
                    ui.label(RichText::new("2. 어느 단계부터 시작할까요?").font(bold(20.0)));
                    ui.label(RichText::new("이미 아는 단계는 건너뛸 수 있어요. 나중에 프로필에서 바꿀 수도 있어요.").font(font(14.0)).color(muted()));
                    ui.add_space(4.0);
                    let lv = [
                        (0usize, "기초부터", "인사와 꼭 필요한 말", PRIMARY),
                        (crate::data::LEVELS[1].0, "초급부터", "생활 속 표현 (기초는 건너뛰기)", ORANGE),
                        (crate::data::LEVELS[2].0, "중급부터", "시제·이유·비교 (앞 단계는 건너뛰기)", Color32::from_rgb(140, 100, 230)),
                    ];
                    for (start, title, desc, c) in lv {
                        if Self::choice_box(ui, vec2(w, 108.0), self.welcome_level == start, title, desc, "", c) {
                            self.welcome_level = start;
                        }
                        ui.add_space(6.0);
                    }
                    // not sure: a short test decides
                    if outline_button(ui, "잘 모르겠어요 · 실력 테스트(12문제)", vec2(w, 48.0), PRIMARY).clicked() {
                        if self.welcome_gender == 0 {
                            self.welcome_test_hint = true;
                        } else {
                            self.p.gender = self.welcome_gender;
                            self.start(LessonKind::Placement, 0.0);
                        }
                    }
                    if self.welcome_test_hint && self.welcome_gender == 0 {
                        ui.label(RichText::new("먼저 위에서 말투를 골라 주세요").font(font(14.0)).color(RED));
                    }
                    ui.add_space(12.0);
                    card_frame().show(ui, |ui| {
                        ui.set_width(w - 40.0);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                            paint_note(ui.painter(), r.center(), 30.0, RED);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("틀려도 괜찮아요").font(bold(17.0)));
                                ui.label(
                                    RichText::new("틀린 문제는 '오답 노트'에 모였다가 다시 나와요. 두 번 연달아 맞히면 졸업해요.")
                                        .font(font(14.0))
                                        .color(muted()),
                                );
                            });
                        });
                    });
                    ui.add_space(26.0);
                    let ready = self.welcome_gender != 0;
                    if button3d(ui, if ready { "시작하기" } else { "말투를 골라 주세요" }, vec2(w, 54.0), PRIMARY, ready).clicked() {
                        self.p.gender = self.welcome_gender;
                        self.p.skip_to(self.welcome_level);
                    }
                    ui.add_space(20.0);
                });
            });
        });
    }
}

// ---------------------------------------------------------------- lesson screen

impl App {
    fn lesson_screen(&mut self, ui: &mut Ui, now: f64) {
        let Some(mut run) = self.run.take() else { return };
        let mut quit = false;
        let mut finished = false;

        // ---- header
        let tight = compact(ui.ctx());
        egui::Panel::top("lesson_top")
            .exact_size(if tight { 60.0 } else { 84.0 })
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(surface()))
            .show(ui, |ui| {
                let full = ui.max_rect();
                let w = 900.0f32.min(full.width() - 60.0);
                let row = Rect::from_center_size(full.center(), vec2(w, 40.0));
                // close
                let close = Rect::from_center_size(Pos2::new(row.left() + 16.0, row.center().y), vec2(36.0, 36.0));
                let resp = ui.interact(close, ui.scope_id().with("close"), Sense::click());
                let p = ui.painter();
                paint_cross(p, close.center(), 22.0, if resp.hovered() { fg() } else { muted() }, 3.0);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    run.confirm_quit = true;
                }
                // progress bar
                let total = run.queue.len().max(1);
                let done = run.pos + if run.feedback == Some(true) { 1 } else { 0 };
                let bar = Rect::from_min_max(Pos2::new(row.left() + 52.0, row.center().y - 6.0), Pos2::new(row.right() - 90.0, row.center().y + 6.0));
                let p = ui.painter();
                progress_bar(p, bar, done as f32 / total as f32, PRIMARY);
                if run.combo >= 3 {
                    p.text(bar.center_top() - vec2(0.0, 6.0), Align2::CENTER_BOTTOM, format!("{}연속 정답", run.combo), bold(14.0), ORANGE);
                }
                // what kind of lesson, and how many missed so far
                let hc = Pos2::new(row.right() - 62.0, row.center().y);
                let (label, c) = match run.kind {
                    LessonKind::Practice => ("복습".to_string(), BLUE),
                    LessonKind::Mistakes => ("오답".to_string(), RED),
                    LessonKind::Letters | LessonKind::Spelling => ("글자".to_string(), PRIMARY),
                    LessonKind::Vowels => ("모음".to_string(), PRIMARY),
                    LessonKind::ConsonantClass => ("계급".to_string(), PRIMARY),
                    LessonKind::ToneRules => ("성조".to_string(), PRIMARY),
                    LessonKind::Finals => ("받침".to_string(), PRIMARY),
                    LessonKind::Reading | LessonKind::SentenceReading | LessonKind::Signs => ("읽기".to_string(), PRIMARY),
                    LessonKind::Digits => ("숫자".to_string(), PRIMARY),
                    LessonKind::ToneEar => ("성조".to_string(), PRIMARY),
                    LessonKind::Prices => ("가격".to_string(), PRIMARY),
                    LessonKind::Times => ("시간".to_string(), PRIMARY),
                    LessonKind::Dates => ("날짜".to_string(), PRIMARY),
                    LessonKind::Confusables => ("헷갈림".to_string(), PRIMARY),
                    LessonKind::Dialogue | LessonKind::Scene { .. } => ("대화".to_string(), PRIMARY),
                    LessonKind::Placement => ("테스트".to_string(), PRIMARY),
                    _ => (format!("{}", run.missed.len()), if run.missed.is_empty() { muted() } else { RED }),
                };
                paint_note(p, hc, 26.0, c);
                p.text(hc + vec2(20.0, 0.0), Align2::LEFT_CENTER, label, bold(17.0), c);
            });

        if run.confirm_quit {
            egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(surface())).show(ui, |ui| {
                let r = ui.max_rect();
                ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_center_size(r.center(), vec2(420.0, 360.0))), |ui| {
                    ui.vertical_centered(|ui| {
                        let (mr, _) = ui.allocate_exact_size(vec2(160.0, 130.0), Sense::hover());
                        paint_mascot(ui.painter(), mr.center(), 48.0, false);
                        ui.label(RichText::new("정말 그만할까요?").font(bold(22.0)));
                        ui.label(RichText::new("지금 그만두면 이번 레슨의 진행 상황이 사라져요.").font(font(15.0)).color(muted()));
                        ui.add_space(14.0);
                        if button3d(ui, "계속 학습하기", vec2(300.0, 50.0), PRIMARY, true).clicked() {
                            run.confirm_quit = false;
                        }
                        ui.add_space(6.0);
                        if outline_button(ui, "그만하기", vec2(300.0, 48.0), RED).clicked() {
                            quit = true;
                        }
                    });
                });
            });
            if !quit {
                self.run = Some(run);
            }
            return;
        }

        // ---- footer
        let can_check = match &run.ex().body {
            Body::Choice { .. } => run.st.selected.is_some(),
            Body::Tiles { .. } => !run.st.placed.is_empty(),
            Body::Match { .. } => false,
            Body::Flash { shadow, .. } => *shadow || run.st.flipped,
        };
        let is_match = matches!(run.ex().body, Body::Match { .. });
        let flash: Option<bool> = match &run.ex().body {
            Body::Flash { shadow, .. } => Some(*shadow),
            _ => None,
        };
        let flipped = run.st.flipped;
        let mut do_flip = false;
        let mut do_replay = false;
        let mut do_check = false;
        let mut do_continue = false;
        let mut do_skip = false;
        let (enter, backspace, digit) = ui.input(|i| {
            let mut d = None;
            let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            for (k, key) in keys.iter().enumerate() {
                if i.key_pressed(*key) {
                    d = Some(k);
                }
            }
            (i.key_pressed(Key::Enter), i.key_pressed(Key::Backspace), d)
        });
        if enter {
            if run.feedback.is_some() {
                do_continue = true;
            } else if can_check {
                do_check = true;
            } else if flash.is_some() {
                do_flip = true;
            }
        }

        let fb = run.feedback;
        let footer_fill = match fb {
            Some(true) => green_soft(),
            Some(false) => red_soft(),
            None => surface(),
        };
        let narrow_fb = fb.is_some() && ui.available_width() < 700.0;
        egui::Panel::bottom("lesson_bottom")
            .exact_size(if narrow_fb { 200.0 } else if tight { 92.0 } else { 130.0 })
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(footer_fill))
            .show(ui, |ui| {
                let full = ui.max_rect();
                if fb.is_none() {
                    ui.painter().line_segment([full.left_top(), full.right_top()], Stroke::new(2.0, border()));
                }
                let w = 900.0f32.min(full.width() - 60.0);
                // two buttons side by side must fit even on a 320 dp wide phone
                let btn_r = ((w - 12.0) * 0.55).min(190.0);
                let btn_l = ((w - 12.0) * 0.45).min(150.0);
                let row = Rect::from_center_size(full.center(), vec2(w, if narrow_fb { 160.0 } else { 60.0 }));
                ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
                    ui.horizontal_centered(|ui| match fb {
                        None if flash == Some(true) => {
                            if outline_button(ui, "다시 듣기", vec2(btn_l, 52.0), PRIMARY).clicked() {
                                do_replay = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if button3d(ui, "따라 했어요", vec2(btn_r, 52.0), PRIMARY, true).clicked() {
                                    do_check = true;
                                }
                            });
                        }
                        None if flash == Some(false) => {
                            if !flipped {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button3d(ui, "뜻 보기", vec2(w.min(320.0), 52.0), BLUE, true).clicked() {
                                        do_flip = true;
                                    }
                                });
                            } else {
                                if outline_button(ui, "아직 어려워요", vec2(btn_r, 52.0), RED).clicked() {
                                    do_skip = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button3d(ui, "알아요", vec2(btn_r, 52.0), PRIMARY, true).clicked() {
                                        do_check = true;
                                    }
                                });
                            }
                        }
                        None => {
                            if !is_match {
                                if outline_button(ui, "건너뛰기", vec2(btn_l, 52.0), muted()).clicked() {
                                    do_skip = true;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !is_match && button3d(ui, "확인", vec2(btn_r, 52.0), PRIMARY, can_check).clicked() {
                                    do_check = true;
                                }
                            });
                        }
                        Some(ok) => {
                            let c = if ok { GREEN } else { RED };
                            let title = if ok && is_match && run.st.match_wrong > 0 {
                                format!("완료 · 실수 {}번", run.st.match_wrong)
                            } else if ok {
                                ["훌륭해요", "정답이에요!", "잘했어요!", "완벽해요!"][run.pos % 4].to_string()
                            } else if flash == Some(false) {
                                "복습 노트에 넣을게요".to_string()
                            } else {
                                "정답:".to_string()
                            };
                            let detail: Option<String> = if ok && is_match && run.st.match_wrong > 0 {
                                Some("틀린 짝은 복습 목록에 넣어 둘게요.".to_string())
                            } else if let Some(note) = &run.note {
                                Some(note.clone())
                            } else if !ok && !run.ex().solution.is_empty() {
                                Some(run.ex().solution.clone())
                            } else {
                                None
                            };
                            let paint_icon = |ui: &mut Ui, size: f32| {
                                let (ir, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
                                let p = ui.painter();
                                p.circle_filled(ir.center(), size * 0.47, surface());
                                if ok {
                                    paint_check(p, ir.center(), size * 0.47, c, 6.0);
                                } else {
                                    paint_cross(p, ir.center(), size * 0.47, c, 6.0);
                                }
                            };
                            if narrow_fb {
                                // Phone: the text gets the full width, the button sits below it.
                                ui.vertical(|ui| {
                                    ui.horizontal_top(|ui| {
                                        paint_icon(ui, 48.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(w - 64.0);
                                            ui.label(RichText::new(&title).font(bold(20.0)).color(ink(c, 0.8)));
                                            if let Some(d) = &detail {
                                                ui.add(egui::Label::new(RichText::new(d).font(font(15.0)).color(ink(c, 0.75))).wrap());
                                            }
                                        });
                                    });
                                    ui.add_space(10.0);
                                    if button3d(ui, "계속", vec2(w, 52.0), c, true).clicked() {
                                        do_continue = true;
                                    }
                                });
                            } else {
                                paint_icon(ui, 64.0);
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(&title).font(bold(22.0)).color(ink(c, 0.8)));
                                    if let Some(d) = &detail {
                                        ui.label(RichText::new(d).font(font(15.0)).color(ink(c, 0.75)));
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button3d(ui, "계속", vec2(btn_r, 52.0), c, true).clicked() {
                                        do_continue = true;
                                    }
                                });
                            }
                        }
                    });
                });
            });

        // ---- content
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(surface())).show(ui, |ui| {
            let full = ui.max_rect();
            let w = 640.0f32.min(full.width() - 60.0);
            let area = Rect::from_min_max(Pos2::new(full.center().x - w / 2.0, full.top() + if tight { 6.0 } else { 24.0 }), Pos2::new(full.center().x + w / 2.0, full.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    self.exercise_ui(ui, &mut run, now, digit, backspace);
                });
            });
        });

        // ---- actions
        if do_flip {
            run.st.flipped = true;
        }
        if do_replay {
            if let Some(t) = run.ex().speak.clone() {
                self.audio.speak(&t, true);
            }
        }
        if do_skip {
            do_check = true;
            run.st.selected = None;
            run.st.placed.clear();
            self.check(&mut run, true);
        } else if do_check {
            self.check(&mut run, false);
        }
        // matching finishes on its own
        if is_match && run.feedback.is_none() && !run.st.matched_left.is_empty() && run.st.matched_left.iter().all(|m| *m) {
            run.feedback = Some(true);
            let words = run.ex().words.clone();
            for (k, w) in words.iter().enumerate() {
                if !run.st.match_bad.contains(&k) {
                    self.p.record(*w, true);
                }
            }
            if run.st.match_wrong == 0 {
                run.combo += 1;
                if !run.queue[run.pos].1 {
                    run.first_right += 1;
                }
            } else {
                run.combo = 0;
                run.mistakes += run.st.match_wrong;
            }
            self.audio.effect(true);
        }
        if do_continue && run.feedback.is_some() {
            run.pos += 1;
            run.st = ExState::default();
            run.feedback = None;
            run.note = None;
            if run.pos >= run.queue.len() {
                finished = true;
            }
        }
        let _ = do_check;
        if quit {
            self.run = None;
        } else if finished {
            self.finish(run, now);
        } else {
            self.run = Some(run);
        }
    }

    fn check(&mut self, run: &mut Run, skipped: bool) {
        let ok = if skipped {
            false
        } else {
            match &run.ex().body {
                Body::Choice { correct, .. } => run.st.selected == Some(*correct),
                Body::Tiles { tiles, accepted, joiner } => {
                    let got: Vec<&str> = run.st.placed.iter().map(|&i| tiles[i].main.as_str()).collect();
                    let got = got.join(joiner);
                    match accepted.iter().position(|a| a.join(joiner) == got) {
                        Some(0) => true,
                        Some(_) => {
                            run.note = Some(format!("이렇게도 말해요: {}", accepted[0].join(joiner)));
                            true
                        }
                        None => false,
                    }
                }
                Body::Match { .. } => true,
                Body::Flash { .. } => true,
            }
        };
        run.feedback = Some(ok);
        if !run.queue[run.pos].1 {
            run.results.push(ok);
            // "which tone is this?" questions: remember how each tone goes, for the profile
            if let Body::Choice { options, correct } = &run.ex().body {
                if let Some(card) = options.get(*correct).filter(|c| !c.thai) {
                    if let Some(tone) = crate::data::TONES.iter().find(|t| card.main == format!("{}  {}", t.mark, t.name)) {
                        let e = self.p.tone_stats.entry(tone.name.to_string()).or_insert((0, 0));
                        if ok {
                            e.0 += 1;
                        } else {
                            e.1 += 1;
                        }
                    }
                }
            }
        }
        if run.kind == LessonKind::Placement {
            // a test, not practice: no notebook, no second try, no memory records
            self.audio.effect(ok);
            return;
        }
        // Remember how each practised word went (a skip counts as "not known yet").
        let words = run.ex().words.clone();
        for w in words {
            self.p.record(w, ok);
        }
        // Sentences get their own review schedule (only real tests: not the repeat-aloud card).
        if let (Some((u, si)), false) = (run.ex().sentence, matches!(run.ex().body, Body::Flash { .. })) {
            self.p.record_sentence(u, si, ok);
        }
        if ok {
            run.combo += 1;
            // A right answer on the first try counts toward leaving the notebook.
            // (The retry at the end of a lesson right after a mistake does not.)
            if !run.queue[run.pos].1 {
                run.first_right += 1;
                let ex = run.ex().clone();
                let mut graduated = 0;
                if let Some((u, si)) = ex.sentence {
                    graduated += self.p.note_right(u, si, true) as usize;
                } else {
                    for (u, i) in &ex.words {
                        graduated += self.p.note_right(*u, *i, false) as usize;
                    }
                }
                run.graduated += graduated;
            }
            if let Some(t) = run.ex().solution_speak.clone() {
                self.audio.speak(&t, false);
            }
        } else {
            run.combo = 0;
            run.mistakes += 1;
            // Into the mistake notebook (a skip counts too: it comes back later).
            let ex = run.ex().clone();
            if let Some((u, si)) = ex.sentence {
                self.p.note_wrong(u, si, true);
            } else {
                for (u, i) in &ex.words {
                    self.p.note_wrong(*u, *i, false);
                }
            }
            if !ex.solution.is_empty() && !run.missed.contains(&ex.solution) {
                run.missed.push(ex.solution.clone());
            }
            if !run.queue[run.pos].1 {
                let again = run.queue[run.pos].0.clone();
                run.queue.push((again, true));
            }
        }
        self.audio.effect(ok);
    }

    fn exercise_ui(&mut self, ui: &mut Ui, run: &mut Run, now: f64, digit: Option<usize>, backspace: bool) {
        let w = ui.available_width();
        let ex = run.ex().clone();
        let locked = run.feedback.is_some();
        let retry = run.queue[run.pos].1;
        let tight = compact(ui.ctx());
        let gap = if tight { 10.0 } else { 18.0 };

        // auto speak once
        if !run.st.spoke {
            run.st.spoke = true;
            if let Some(t) = &ex.speak {
                self.audio.speak(t, false);
            }
        }

        // badge
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (label, c) = if retry { ("다시 도전", ORANGE) } else { (ex.badge, Color32::from_rgb(140, 100, 230)) };
            let g = ui.painter().layout_no_wrap(label.into(), bold(14.0), c);
            let (r, _) = ui.allocate_exact_size(g.size() + vec2(20.0, 10.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(8), lighten(c, 0.85));
            ui.painter().galley(r.center() - g.size() / 2.0, g, c);
        });
        ui.add_space(if tight { 4.0 } else { 6.0 });
        ui.label(RichText::new(&ex.title).font(bold(if tight { 20.0 } else { 22.0 })));
        ui.add_space(if tight { 10.0 } else { 16.0 });

        // prompt
        if ex.listen_only {
            ui.horizontal(|ui| {
                if speaker_button(ui, 92.0, PRIMARY).clicked() {
                    if let Some(t) = &ex.speak {
                        self.audio.speak(t, false);
                    }
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    let r = outline_button(ui, "천천히 듣기", vec2(140.0, 44.0), PRIMARY);
                    if r.clicked() {
                        if let Some(t) = &ex.speak {
                            self.audio.speak(t, true);
                        }
                    }
                });
            });
            if !self.audio.available() {
                ui.label(RichText::new("이 컴퓨터에는 태국어 음성이 없어요.").font(font(14.0)).color(muted()));
            }
            ui.add_space(20.0);
        } else if let Some(pr) = &ex.prompt_thai {
            // On a phone the elephant leaves the bubble too little room, so it steps aside there.
            // A Thai word must never be split in the middle: the font shrinks until it fits on one line.
            let avail = ui.available_width();
            let with_mascot = avail >= 520.0;
            // a long sentence on a phone: the speaker button goes above the text, so the text gets the whole width
            let stacked = !with_mascot && text_size(ui, &pr.th, bold(22.0)).x > avail - 112.0;
            let budget = (avail - if with_mascot { 116.0 } else { 0.0 } - if stacked { 40.0 } else { 112.0 }).max(80.0);
            let mut th_size = 30.0f32;
            while th_size > 15.0 && text_size(ui, &pr.th, bold(th_size)).x > budget {
                th_size -= 1.0;
            }
            ui.horizontal(|ui| {
                // mascot with speech bubble
                if with_mascot {
                    let (mr, _) = ui.allocate_exact_size(vec2(110.0, 120.0), Sense::hover());
                    paint_mascot(ui.painter(), mr.center() + vec2(0.0, 6.0), 36.0, false);
                    ui.add_space(6.0);
                }
                let frame = egui::Frame::NONE
                    .stroke(Stroke::new(2.0, border()))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(if tight { Margin::symmetric(14, 8) } else { Margin::symmetric(16, 12) });
                let resp = frame.show(ui, |ui| {
                    let layout = if stacked { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Min) };
                    ui.with_layout(layout, |ui| {
                        if speaker_button(ui, 44.0, PRIMARY).clicked() {
                            if let Some(t) = &ex.speak {
                                self.audio.speak(t, false);
                            }
                        }
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(RichText::new(&pr.th).font(bold(th_size)).color(fg())).wrap_mode(if text_size(ui, &pr.th, bold(th_size)).x <= budget { egui::TextWrapMode::Extend } else { egui::TextWrapMode::Wrap }));
                            // pronunciation and tone arrows on one line (like the answer cards), so the bubble stays short
                            if !pr.pron.is_empty() || !pr.tones.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if !pr.pron.is_empty() {
                                        ui.label(RichText::new(&pr.pron).font(font(15.0)).color(muted()));
                                    }
                                    if !pr.tones.is_empty() {
                                        ui.label(RichText::new(&pr.tones).font(bold(15.0)).color(TONE))
                                            .on_hover_text("성조: → 평성   ↓ 저성   ↘ 하강   ↑ 고성   ↗ 상승");
                                    }
                                });
                            }
                        });
                    });
                });
                // bubble tail
                if with_mascot {
                    let r = resp.response.rect;
                    let tip = Pos2::new(r.left() - 12.0, r.center().y + 6.0);
                    let p = ui.painter();
                    p.add(egui::Shape::convex_polygon(vec![Pos2::new(r.left() + 1.0, r.center().y - 4.0), tip, Pos2::new(r.left() + 1.0, r.center().y + 14.0)], surface(), Stroke::NONE));
                    p.line_segment([Pos2::new(r.left(), r.center().y - 4.0), tip], Stroke::new(2.0, border()));
                    p.line_segment([tip, Pos2::new(r.left(), r.center().y + 14.0)], Stroke::new(2.0, border()));
                }
            });
            ui.add_space(gap);
        } else if let Some(ko) = &ex.prompt_ko {
            let avail = ui.available_width();
            let with_mascot = avail >= 520.0;
            let text_w = (avail - if with_mascot { 116.0 } else { 0.0 } - 40.0).max(120.0);
            ui.horizontal(|ui| {
                if with_mascot {
                    let (mr, _) = ui.allocate_exact_size(vec2(110.0, 110.0), Sense::hover());
                    paint_mascot(ui.painter(), mr.center(), 34.0, false);
                    ui.add_space(6.0);
                }
                egui::Frame::NONE
                    .stroke(Stroke::new(2.0, border()))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(if tight { Margin::symmetric(16, 10) } else { Margin::symmetric(18, 14) })
                    .show(ui, |ui| {
                        ui.set_max_width(text_w);
                        ui.add(egui::Label::new(RichText::new(ko).font(bold(20.0))).wrap());
                    });
            });
            ui.add_space(gap);
        }

        match &ex.body {
            Body::Choice { options, correct } => {
                if !locked {
                    if let Some(d) = digit {
                        if d < options.len() {
                            run.st.selected = Some(d);
                            if options[d].thai {
                                self.audio.speak(&options[d].main, false);
                            }
                        }
                    }
                }
                let two_cols = options.iter().all(|o| !o.thai || o.sub.is_empty()) && w > 500.0;
                let two_line = options.iter().any(|o| !o.sub.is_empty());
                let card_h = match (options.iter().any(|o| o.thai && !o.sub.is_empty()), tight) {
                    (true, false) => 76.0,
                    (false, false) => 62.0,
                    (true, true) => 66.0,
                    (false, true) => if two_line { 60.0 } else { 54.0 },
                };
                let cols = if two_cols { 2 } else { 1 };
                let cw = (w - 12.0 * (cols as f32 - 1.0)) / cols as f32;
                for chunk in (0..options.len()).collect::<Vec<_>>().chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for &i in chunk {
                            let look = if locked {
                                if i == *correct && run.feedback == Some(false) {
                                    Look::Right
                                } else if Some(i) == run.st.selected {
                                    if i == *correct { Look::Right } else { Look::Wrong }
                                } else {
                                    Look::Normal
                                }
                            } else if Some(i) == run.st.selected {
                                Look::Selected
                            } else {
                                Look::Normal
                            };
                            let r = choice_card(ui, i + 1, &options[i], vec2(cw, card_h), look, !locked);
                            if r.clicked() && !locked {
                                run.st.selected = Some(i);
                                if options[i].thai {
                                    self.audio.speak(&options[i].main, false);
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            }
            Body::Tiles { tiles, .. } => {
                if !locked {
                    if backspace {
                        run.st.placed.pop();
                    }
                    if let Some(d) = digit {
                        if d < tiles.len() && !run.st.placed.contains(&d) {
                            run.st.placed.push(d);
                            if tiles[d].thai {
                                self.audio.speak(&tiles[d].main, false);
                            }
                        }
                    }
                }
                // answer area with lines
                let line_h = match (tiles.iter().any(|t| t.thai), tight) { (true, false) => 76.0, (false, false) => 60.0, (true, true) => 70.0, (false, true) => 56.0 };
                // On a short screen use one answer line when the answer (and what is placed so far) fits on it.
                let row_w = |idx: &mut dyn Iterator<Item = usize>| -> f32 { idx.map(|i| tile_size(ui, &tiles[i]).x + 8.0).sum() };
                let answer_w = match &ex.body {
                    Body::Tiles { accepted, .. } => accepted.first().map(|a| {
                        let mut used: Vec<usize> = vec![];
                        for part in a {
                            if let Some(i) = (0..tiles.len()).find(|i| !used.contains(i) && &tiles[*i].main == part) {
                                used.push(i);
                            }
                        }
                        row_w(&mut used.into_iter())
                    }),
                    _ => None,
                }
                .unwrap_or(f32::MAX);
                let placed_w = row_w(&mut run.st.placed.iter().copied());
                let lines = if tight && answer_w.max(placed_w) <= w { 1 } else { 2 };
                let (area, _) = ui.allocate_exact_size(vec2(w, line_h * lines as f32 + 10.0), Sense::hover());
                let p = ui.painter();
                for k in 1..=lines {
                    let y = area.top() + line_h * k as f32 + 2.0;
                    p.line_segment([Pos2::new(area.left(), y), Pos2::new(area.right(), y)], Stroke::new(2.0, border()));
                }
                let mut remove: Option<usize> = None;
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(0.0, 6.0))));
                {
                    let ui = &mut child;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, line_h - tiles.iter().map(|t| tile_size(ui, t).y).fold(0.0, f32::max) + 0.0);
                        for (k, &ti) in run.st.placed.iter().enumerate() {
                            let look = match run.feedback {
                                Some(true) => Look::Right,
                                Some(false) => Look::Wrong,
                                None => Look::Normal,
                            };
                            if tile(ui, &tiles[ti], look).clicked() && !locked {
                                remove = Some(k);
                            }
                        }
                    });
                }
                if let Some(k) = remove {
                    run.st.placed.remove(k);
                }
                ui.add_space(if tight { 12.0 } else { 28.0 });
                // tile bank
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 12.0);
                    for (i, t) in tiles.iter().enumerate() {
                        let used = run.st.placed.contains(&i);
                        let look = if used { Look::Ghost } else if locked { Look::Faded } else { Look::Normal };
                        if tile(ui, t, look).clicked() && !used && !locked {
                            run.st.placed.push(i);
                            if t.thai {
                                self.audio.speak(&t.main, false);
                            }
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("타일을 눌러 문장을 만들고, 다시 누르면 빠져요. (숫자 키, 지우기 키도 쓸 수 있어요)").font(font(12.0)).color(muted()));
            }
            Body::Flash { th, pron, tones, ko, shadow } => {
                let big = if *shadow { 30.0 } else { 46.0 };
                let height = if *shadow { if notify::rec_supported() { 190.0 } else if tight { 240.0 } else { 300.0 } } else if tight { 240.0 } else { 280.0 };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, height), if *shadow || locked { Sense::hover() } else { Sense::click() });
                let back = run.st.flipped && !*shadow;
                let p = ui.painter();
                let fill = if back { primary_soft() } else { surface() };
                soft_shadow(p, rect, CornerRadius::same(22), 0.8);
                p.rect_filled(rect, CornerRadius::same(22), fill);
                p.rect_stroke(rect, CornerRadius::same(22), Stroke::new(2.0, if back { PRIMARY } else { border() }), StrokeKind::Inside);
                let cx = rect.center().x;
                if back {
                    p.text(Pos2::new(cx, rect.top() + 44.0), Align2::CENTER_CENTER, th, bold(30.0), muted());
                    p.text(Pos2::new(cx, rect.center().y), Align2::CENTER_CENTER, ko, bold(32.0), ink(PRIMARY, 0.7));
                    p.text(Pos2::new(cx, rect.bottom() - 30.0), Align2::CENTER_CENTER, "눌러서 다시 뒤집기", font(14.0), muted());
                } else {
                    let g = p.layout(th.clone(), bold(big), fg(), rect.width() - 40.0);
                    let top = rect.top() + if *shadow && notify::rec_supported() { 60.0 } else { 70.0 };
                    p.galley(Pos2::new(cx - g.size().x / 2.0, top), g.clone(), fg());
                    let mut y = top + g.size().y + 14.0;
                    paint_pron(p, Pos2::new(cx, y + 8.0), true, pron, tones, 17.0);
                    y += 34.0;
                    if *shadow {
                        let g2 = p.layout(ko.clone(), font(17.0), muted(), rect.width() - 40.0);
                        p.galley(Pos2::new(cx - g2.size().x / 2.0, y + 6.0), g2, muted());
                    } else {
                        p.text(Pos2::new(cx, rect.bottom() - 30.0), Align2::CENTER_CENTER, if locked { "" } else { "카드를 눌러 뜻 보기" }, font(14.0), muted());
                    }
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !locked && !*shadow {
                    run.st.flipped = !run.st.flipped;
                }
                // speaker on the card
                let sp = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + if *shadow && notify::rec_supported() { 34.0 } else { 36.0 }), vec2(48.0, 52.0));
                if !back {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sp));
                    if speaker_button(&mut child, 44.0, PRIMARY).clicked() {
                        self.audio.speak(th, false);
                    }
                }
                if *shadow {
                    ui.add_space(if notify::rec_supported() { 8.0 } else { 14.0 });
                    if notify::rec_supported() {
                        // each card starts without a recording
                        if self.rec_key != run.pos {
                            if self.rec != RecUi::Idle {
                                notify::rec_clear();
                            }
                            self.rec = RecUi::Idle;
                            self.rec_mine.clear();
                            self.rec_native.clear();
                            self.rec_key = run.pos;
                        }
                        if let RecUi::Recording(t0) = self.rec {
                            if now - t0 > 12.0 {
                                self.finish_recording(th);
                            }
                        }
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| match self.rec {
                            RecUi::Idle => {
                                if button3d(ui, "● 녹음하기", vec2(150.0, 46.0), RED, true).clicked() {
                                    match notify::rec_start() {
                                        notify::RecStart::Ok => self.rec = RecUi::Recording(now),
                                        notify::RecStart::NeedPermission => self.toast("마이크 허용 후 다시 눌러 주세요", now),
                                        _ => self.toast("녹음을 시작하지 못했어요", now),
                                    }
                                }
                            }
                            RecUi::Recording(t0) => {
                                if button3d(ui, &format!("■ 멈추기 {:.0}초", now - t0), vec2(170.0, 46.0), RED, true).clicked() {
                                    self.finish_recording(th);
                                }
                            }
                            RecUi::Have => {
                                if outline_button(ui, "▶ 내 소리", vec2(110.0, 46.0), PRIMARY).clicked() {
                                    notify::rec_play();
                                }
                                if outline_button(ui, "▶ 원어민", vec2(110.0, 46.0), PRIMARY).clicked() {
                                    self.audio.speak(th, false);
                                }
                                if outline_button(ui, "다시 녹음", vec2(110.0, 46.0), fg()).clicked() {
                                    notify::rec_clear();
                                    self.rec = RecUi::Idle;
                                    self.rec_mine.clear();
                                }
                            }
                        });
                        if self.rec == RecUi::Have {
                            ui.add_space(6.0);
                            paint_pitch_compare(ui, &self.rec_native, &self.rec_mine);
                        } else if matches!(self.rec, RecUi::Idle) {
                            ui.add_space(4.0);
                            ui.label(RichText::new("녹음한 소리의 높낮이를 원어민과 겹쳐 보여 드려요 (채점은 안 해요)").font(font(12.0)).color(muted()));
                        }
                    } else {
                        ui.label(RichText::new("입 모양을 크게 하고, 들은 대로 소리 내어 읽어 보세요. 스스로 체크해요.").font(font(14.0)).color(muted()));
                    }
                }
            }
            Body::Match { left, right, right_to_left } => {
                if run.st.matched_left.is_empty() {
                    run.st.matched_left = vec![false; left.len()];
                    run.st.matched_right = vec![false; right.len()];
                }
                if let Some((_, _, t)) = run.st.wrong_pair {
                    if now - t > 0.6 {
                        run.st.wrong_pair = None;
                    }
                }
                let cw = (w - 16.0) / 2.0;
                let mut click_l = None;
                let mut click_r = None;
                for i in 0..left.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        let wl = run.st.wrong_pair.map(|(l, _, _)| l == i).unwrap_or(false);
                        let look_l = if run.st.matched_left[i] {
                            Look::Faded
                        } else if wl {
                            Look::Wrong
                        } else if run.st.m_left == Some(i) {
                            Look::Selected
                        } else {
                            Look::Normal
                        };
                        if choice_card(ui, i + 1, &left[i], vec2(cw, 72.0), look_l, !run.st.matched_left[i]).clicked() {
                            click_l = Some(i);
                        }
                        let wr = run.st.wrong_pair.map(|(_, r, _)| r == i).unwrap_or(false);
                        let look_r = if run.st.matched_right[i] {
                            Look::Faded
                        } else if wr {
                            Look::Wrong
                        } else if run.st.m_right == Some(i) {
                            Look::Selected
                        } else {
                            Look::Normal
                        };
                        if choice_card(ui, i + 1 + left.len(), &right[i], vec2(cw, 72.0), look_r, !run.st.matched_right[i]).clicked() {
                            click_r = Some(i);
                        }
                    });
                    ui.add_space(4.0);
                }
                if let Some(d) = digit {
                    if d < left.len() {
                        if !run.st.matched_left[d] {
                            click_l = Some(d);
                        }
                    } else if d - left.len() < right.len() && !run.st.matched_right[d - left.len()] {
                        click_r = Some(d - left.len());
                    }
                }
                if let Some(i) = click_l {
                    run.st.m_left = Some(i);
                    self.audio.speak(&left[i].main, false);
                }
                if let Some(i) = click_r {
                    run.st.m_right = Some(i);
                }
                if let (Some(l), Some(r)) = (run.st.m_left, run.st.m_right) {
                    if right_to_left[r] == l {
                        run.st.matched_left[l] = true;
                        run.st.matched_right[r] = true;
                        self.audio.effect(true);
                    } else {
                        run.st.wrong_pair = Some((l, r, now));
                        run.st.match_wrong += 1;
                        for k in [l, right_to_left[r]] {
                            if !run.st.match_bad.contains(&k) {
                                run.st.match_bad.push(k);
                                if let Some(w) = ex.words.get(k) {
                                    self.p.record(*w, false);
                                    self.p.note_wrong(w.0, w.1, false);
                                    let wd = &UNITS[w.0].words[w.1];
                                    let line = format!("{} = {}", wd.th, wd.ko);
                                    if !run.missed.contains(&line) {
                                        run.missed.push(line);
                                    }
                                }
                            }
                        }
                        self.audio.effect(false);
                    }
                    run.st.m_left = None;
                    run.st.m_right = None;
                }
            }
        }
    }

    // ------------------------------------------------------------ summary

    fn summary_screen(&mut self, ui: &mut Ui, now: f64) {
        let Some(s) = self.summary.as_ref() else { return };
        let mut close = false;
        let mut again = false;
        let mut redo = false;
        let notebook_n = self.p.notebook.len();
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(surface())).show(ui, |ui| {
            let r = ui.max_rect();
            let top = if s.missed.is_empty() { (r.height() - 600.0).max(0.0) / 2.0 } else { 10.0 };
            let sw = (r.width() - 32.0).min(560.0);
            let area = Rect::from_min_max(Pos2::new(r.center().x - sw / 2.0, r.top() + top), Pos2::new(r.center().x + sw / 2.0, r.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let (mr, _) = ui.allocate_exact_size(vec2(220.0, if s.missed.is_empty() { 170.0 } else { 140.0 }), Sense::hover());
                    let p = ui.painter();
                    // confetti
                    for k in 0..14 {
                        let a = k as f32 * 0.9 + now as f32 * 0.6;
                        let rad = 80.0 + (k % 3) as f32 * 12.0;
                        let c = [PRIMARY, ORANGE, BLUE, GOLD, RED][k % 5];
                        let pos = mr.center() + vec2(a.cos() * rad, a.sin() * rad * 0.6);
                        p.rect_filled(Rect::from_center_size(pos, vec2(8.0, 8.0)), CornerRadius::same(2), c);
                    }
                    paint_mascot(p, mr.center(), 56.0, true);
                    let title = if s.practice {
                        if s.mistake_review { "오답 복습 완료!" } else { "연습 완료!" }
                    } else if s.unit_finished.is_some() {
                        "단원 완료! 축하해요"
                    } else if s.review {
                        "복습 완료!"
                    } else {
                        "레슨 완료!"
                    };
                    ui.label(RichText::new(title).font(bold(28.0)).color(fg()));
                    if let Some(u) = s.unit_finished {
                        ui.label(RichText::new(format!("“{}” 단원을 모두 끝냈어요", UNITS[u].title)).font(font(15.0)).color(muted()));
                    }
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        let boxes = [
                            ("획득 XP", format!("+{}", s.xp), GOLD),
                            ("정확도", format!("{}%", s.accuracy), PRIMARY),
                            ("걸린 시간", format!("{}:{:02}", s.secs / 60, s.secs % 60), BLUE),
                        ];
                        let bw = ((sw - 28.0) / 3.0).min(160.0);
                        let total = bw * 3.0 + 28.0;
                        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                        for (label, value, c) in boxes {
                            let (r, _) = ui.allocate_exact_size(vec2(bw, 100.0), Sense::hover());
                            // quiet cards: the label in grey, the figure in the text colour (XP in the accent)
                            let p = ui.painter();
                            p.rect_filled(r, CornerRadius::same(14), surface());
                            p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.2, border()), StrokeKind::Inside);
                            p.text(Pos2::new(r.center().x, r.top() + 26.0), Align2::CENTER_CENTER, label, font(14.0), muted());
                            p.text(Pos2::new(r.center().x, r.top() + 62.0), Align2::CENTER_CENTER, value, bold(28.0), if c == GOLD { ink(PRIMARY, 0.8) } else { fg() });
                        }
                    });
                    ui.add_space(14.0);
                    if let Some(st) = s.streak_up {
                        ui.horizontal(|ui| {
                            let g = ui.painter().layout_no_wrap(format!("{}일 연속 학습 중!", st), bold(17.0), ORANGE);
                            let tw = g.size().x + 34.0;
                            ui.add_space(((ui.available_width() - tw) / 2.0).max(0.0));
                            let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                            paint_flame(ui.painter(), r.center(), 28.0, ORANGE);
                            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                            ui.painter().galley(r.min, g, ORANGE);
                        });
                        if self.rest_used {
                            ui.add_space(2.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("어제는 쉬었지만, 이번 주 쉬는 날로 연속 기록을 지켰어요").font(font(14.0)).color(muted()));
                            });
                        }
                    }
                    if s.graduated > 0 {
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("오답 노트에서 {}개가 졸업했어요!", s.graduated)).font(bold(17.0)).color(GREEN));
                    }
                    if !s.missed.is_empty() {
                        ui.add_space(14.0);
                        egui::Frame::NONE
                            .fill(red_soft())
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(18, 14))
                            .show(ui, |ui| {
                                ui.set_width(sw - 36.0);
                                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                        paint_note(ui.painter(), r.center(), 22.0, RED);
                                        ui.label(RichText::new(format!("틀린 문제 {}개 · 오답 노트에 담았어요", s.missed.len())).font(bold(if sw < 460.0 { 14.0 } else { 16.0 })).color(ink(RED, 0.8)));
                                    });
                                    for line in s.missed.iter().take(6) {
                                        ui.label(RichText::new(format!("•  {}", line)).font(font(15.0)).color(fg()));
                                    }
                                    if s.missed.len() > 6 {
                                        ui.label(RichText::new(format!("그 밖에 {}개 더", s.missed.len() - 6)).font(font(14.0)).color(muted()));
                                    }
                                });
                            });
                    }
                    ui.add_space(20.0);
                    if button3d(ui, "계속", vec2(sw.min(320.0), 54.0), PRIMARY, true).clicked() {
                        close = true;
                    }
                    ui.add_space(6.0);
                    if notebook_n > 0 {
                        if outline_button(ui, &format!("틀린 문제 바로 다시 풀기 ({})", notebook_n.min(12)), vec2(sw.min(320.0), 48.0), RED).clicked() {
                            redo = true;
                        }
                    } else if !s.practice && outline_button(ui, "연습 한 번 더", vec2(sw.min(320.0), 48.0), PRIMARY).clicked() {
                        again = true;
                    }
                    ui.add_space(20.0);
                });
                });
            });
        });
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            close = true;
        }
        if redo {
            self.start(LessonKind::Mistakes, now);
        } else if again {
            self.start(LessonKind::Practice, now);
        } else if close {
            self.summary = None;
            self.tab = Tab::Learn;
        }
    }
}

#[allow(dead_code)]
fn unused(_: Vec2) {}

#[cfg(test)]
mod backup_tests {
    use super::*;

    #[test]
    fn backup_round_trip_keeps_progress() {
        let mut app_p = Progress::default();
        app_p.done[0] = 3;
        app_p.xp_total = 123;
        app_p.streak = 4;
        app_p.reminder_on = true;
        app_p.note_wrong(0, 2, false);
        let code = format!("{}\n{}", BACKUP_HEADER, ron::to_string(&app_p).unwrap());
        // pasted with surrounding blank lines, as chat apps tend to add
        let back = App::parse_backup(&format!("\n{}\n\n", code)).expect("parse");
        assert_eq!(back.done[0], 3);
        assert_eq!(back.xp_total, 123);
        assert_eq!(back.streak, 4);
        assert!(back.reminder_on);
        assert_eq!(back.notebook.len(), 1);
    }

    #[test]
    fn bad_backup_is_refused() {
        assert!(App::parse_backup("hello").is_err());
        assert!(App::parse_backup("SAWASDEE-BACKUP-1\n(broken").is_err());
    }
}

/// Draws the pitch shape of the native clip (blue) and of the learner's voice (orange) on one small graph.
/// Both are in semitones around each speaker's own middle pitch, stretched to the same width, so the
/// learner compares the up-and-down shape, not the voice height or speed. No verdict is given.
fn paint_pitch_compare(ui: &mut Ui, native: &[f32], mine: &[f32]) {
    let w = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(14), surface());
    p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.2, border()), StrokeKind::Inside);
    let plot = rect.shrink2(vec2(14.0, 16.0));
    if mine.is_empty() || native.is_empty() {
        let g = p.layout("목소리의 높낮이를 잘 잡지 못했어요. 조금 더 크게, 조용한 곳에서 다시 해 보세요".to_string(), font(12.0), muted(), rect.width() - 28.0);
        p.galley(rect.center() - g.size() / 2.0, g, muted());
        return;
    }
    // The vertical range fits the two curves (at least 4.5 semitones tall), so even a small rise or fall fills the graph.
    let all = native.iter().chain(mine.iter());
    let (lo, hi) = all.fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let span = (hi - lo).max(4.5);
    let mid = (hi + lo) / 2.0;
    let line = |curve: &[f32], color: Color32| {
        let pts: Vec<Pos2> = curve
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = plot.left() + plot.width() * i as f32 / (curve.len() - 1) as f32;
                let y = plot.center().y - ((v - mid) / span) * plot.height() * 0.92;
                Pos2::new(x, y)
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(3.0, color)));
    };
    line(native, BLUE);
    line(mine, ORANGE);
    p.text(rect.left_top() + vec2(18.0, 3.0), Align2::LEFT_TOP, "● 원어민", font(12.0), BLUE);
    p.text(rect.left_top() + vec2(84.0, 3.0), Align2::LEFT_TOP, "● 내 소리", font(12.0), ORANGE);
    p.text(rect.right_top() + vec2(-18.0, 3.0), Align2::RIGHT_TOP, "위쪽 = 높은 소리", font(12.0), muted());
}
