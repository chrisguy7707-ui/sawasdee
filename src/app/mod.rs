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

mod learn;
mod lesson_ui;
mod letters;
mod practice;
mod profile;
mod progress;
mod shell;
mod welcome;
mod words;

pub use progress::{Mistake, Progress, WordStat};
use progress::*;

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
static KO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/NotoSansKR-Regular.otf");
static KO_BOLD: &[u8] = include_bytes!("../../assets/fonts/NotoSansKR-Bold.otf");
static TH_VARIABLE: &[u8] = include_bytes!("../../assets/fonts/NotoSansThai-Variable.ttf");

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
                "scenes" | "practice" => {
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
        let (streak_up, rest_used) = self.p.study_day(t);
        if rest_used {
            self.rest_used = true;
        }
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

// ---------------------------------------------------------------- learn tab (path)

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

// ---------------------------------------------------------------- welcome (first run)

// ---------------------------------------------------------------- lesson screen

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
