//! Saved learning progress and the review schedule.

use super::*;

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
pub(super) const INTERVALS: [i32; 7] = [0, 1, 2, 4, 7, 14, 30];

pub(super) fn wkey(u: usize, i: usize) -> String {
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
    pub(crate) fn fix(&mut self) {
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

    /// Count `t` as a study day. Returns the new streak (None if `t` was already counted) and
    /// whether this week's rest day was used to keep the streak over a missed yesterday.
    pub(crate) fn study_day(&mut self, t: i32) -> (Option<u32>, bool) {
        if self.last_day == t {
            return (None, false);
        }
        let mut rest_used = false;
        self.streak = if self.last_day == t - 1 {
            self.streak + 1
        } else if self.last_day == t - 2 && self.rest_ok(t - 1) && self.streak > 0 {
            // missed yesterday only: this week's rest day keeps the streak
            self.rest_week = (t - 1).div_euclid(7);
            rest_used = true;
            self.streak + 1
        } else {
            1
        };
        self.last_day = t;
        self.best_streak = self.best_streak.max(self.streak);
        (Some(self.streak), rest_used)
    }

    /// Can the missed `day` be forgiven? One rest day per week (weeks counted from day / 7).
    pub(crate) fn rest_ok(&self, day: i32) -> bool {
        self.rest_week != day.div_euclid(7)
    }

    pub(crate) fn xp_today(&self) -> u32 {
        *self.xp_by_day.get(&today()).unwrap_or(&0)
    }

    /// The unit and lesson the learner is on now (None when the course is finished).
    pub fn current(&self) -> Option<(usize, usize)> {
        self.done.iter().enumerate().find(|(_, d)| (**d as usize) < LESSONS_PER_UNIT).map(|(u, d)| (u, *d as usize))
    }

    pub(crate) fn words_learned(&self) -> usize {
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

    pub(crate) fn word_learned(&self, unit: usize, word: usize) -> bool {
        self.locked_from.map(|l| unit < l).unwrap_or(true) && (self.done[unit] as usize) > word / 5
    }

    /// Start at a later level: earlier units count as done (moves forward only).
    pub(crate) fn skip_to(&mut self, first_unit: usize) {
        for u in 0..first_unit.min(UNITS.len()) {
            self.done[u] = LESSONS_PER_UNIT as u8;
        }
    }

    /// Put a wrongly answered word or sentence into the mistake notebook.
    pub(crate) fn note_wrong(&mut self, unit: usize, item: usize, sentence: bool) {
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
    pub(crate) fn note_right(&mut self, unit: usize, item: usize, sentence: bool) -> bool {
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
    pub(crate) fn notebook_order(&self) -> Vec<(usize, usize, bool)> {
        let mut list: Vec<&Mistake> = self.notebook.iter().collect();
        list.sort_by_key(|m| (m.streak, std::cmp::Reverse(m.wrong), m.last_day));
        list.into_iter().map(|m| (m.unit, m.item, m.sentence)).collect()
    }

    pub(crate) fn female(&self) -> bool {
        self.gender == 2
    }

    /// Record an answer for a word.
    pub(crate) fn record(&mut self, (u, i): (usize, usize), right: bool) {
        let st = self.stats.entry(wkey(u, i)).or_insert(WordStat { level: 0, due: today(), right: 0, wrong: 0 });
        Self::schedule(st, right);
    }

    /// Record an answer for a whole sentence (built, translated or written down from listening).
    pub(crate) fn record_sentence(&mut self, u: usize, si: usize, right: bool) {
        let st = self.sstats.entry(wkey(u, si)).or_insert(WordStat { level: 0, due: today(), right: 0, wrong: 0 });
        Self::schedule(st, right);
    }

    /// Sentences due for review today, most needed first (only ones already met in a test).
    pub(crate) fn due_sentences(&self) -> Vec<(usize, usize)> {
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
    pub(crate) fn schedule(st: &mut WordStat, right: bool) {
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
    pub(crate) fn review_order(&self) -> Vec<(usize, usize)> {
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
    pub(crate) fn due_count(&self) -> usize {
        let t = today();
        UNITS
            .iter()
            .enumerate()
            .flat_map(|(u, unit)| (0..unit.words.len()).map(move |i| (u, i)))
            .filter(|&(u, i)| self.word_learned(u, i) && self.stat(u, i).map(|s| s.due <= t).unwrap_or(true))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learned_through(units: usize) -> Progress {
        let mut p = Progress::default();
        for u in 0..units {
            p.done[u] = LESSONS_PER_UNIT as u8;
        }
        p
    }

    #[test]
    fn review_schedule_moves_up_and_starts_over() {
        let t = today();
        let mut st = WordStat { level: 0, due: t, right: 0, wrong: 0 };
        Progress::schedule(&mut st, true);
        assert_eq!((st.level, st.due), (1, t + 1));
        // a right answer before the due day does not move it up again
        Progress::schedule(&mut st, true);
        assert_eq!((st.level, st.due, st.right), (1, t + 1, 2));
        Progress::schedule(&mut st, false);
        assert_eq!((st.level, st.due, st.wrong), (0, t, 1));
        // the longest gap is 30 days
        for _ in 0..20 {
            st.due = t;
            Progress::schedule(&mut st, true);
        }
        assert_eq!(st.due, t + 30);
    }

    #[test]
    fn notebook_counts_and_graduates() {
        let mut p = Progress::default();
        p.note_wrong(0, 3, false);
        p.note_wrong(0, 3, false);
        p.note_wrong(0, 3, true);
        assert_eq!(p.notebook.len(), 2, "a word and a sentence with the same index are different entries");
        assert_eq!(p.notebook[0].wrong, 2);
        assert!(!p.note_right(0, 3, false));
        p.note_wrong(0, 3, false); // a mistake resets the run of right answers
        assert!(!p.note_right(0, 3, false));
        assert!(p.note_right(0, 3, false), "two right answers in a row graduate");
        assert_eq!(p.notebook.len(), 1);
        assert!(!p.note_right(5, 5, false), "an answer for something not in the notebook changes nothing");
    }

    #[test]
    fn streak_counts_days_and_one_rest_day_a_week() {
        let mut p = Progress::default();
        let t = 7000; // day numbers: 7000 / 7 = week 1000
        assert_eq!(p.study_day(t), (Some(1), false));
        assert_eq!(p.study_day(t), (None, false), "a second lesson the same day does not count twice");
        assert_eq!(p.study_day(t + 1), (Some(2), false));
        // skipped t + 2: this week's rest day keeps the streak
        assert_eq!(p.study_day(t + 3), (Some(3), true));
        // skipped t + 4 in the same week: no rest day left, start over
        assert_eq!(p.study_day(t + 5), (Some(1), false));
        assert_eq!(p.best_streak, 3);
        // two days missed: start over
        p.study_day(t + 6);
        assert_eq!(p.study_day(t + 9), (Some(1), false));
        // next week has its own rest day
        p.study_day(t + 10);
        assert_eq!(p.study_day(t + 12), (Some(3), true));
    }

    #[test]
    fn shown_streak_drops_to_zero_after_a_gap() {
        let t = today();
        let mut p = Progress { streak: 5, ..Progress::default() };
        p.last_day = t - 1;
        assert_eq!(p.streak_now(), 5);
        p.last_day = t - 3;
        assert_eq!(p.streak_now(), 0);
    }

    #[test]
    fn locked_units_stay_out_of_reviews_and_word_list() {
        // a level skip marked units 0..5 done, but the Play build has only units 0 and 1 unlocked
        let mut p = learned_through(5);
        p.record_sentence(0, 0, false);
        p.record_sentence(3, 0, false);
        p.locked_from = Some(2);
        assert!(p.word_learned(1, 0));
        assert!(!p.word_learned(3, 0));
        assert!(p.review_order().iter().all(|&(u, _)| u < 2));
        assert_eq!(p.due_sentences(), vec![(0, 0)]);
        let open: usize = UNITS[..2].iter().map(|u| u.words.len()).sum();
        assert_eq!(p.due_count(), open);
        p.locked_from = None;
        assert_eq!(p.due_sentences().len(), 2);
    }

    #[test]
    fn words_open_five_per_lesson() {
        let mut p = Progress::default();
        assert_eq!(p.words_learned(), 0);
        p.done[0] = 1;
        assert!(p.word_learned(0, 4));
        assert!(!p.word_learned(0, 5));
        assert_eq!(p.words_learned(), 5.min(UNITS[0].words.len()));
    }

    #[test]
    fn skip_and_current_lesson() {
        let mut p = Progress::default();
        assert_eq!(p.current(), Some((0, 0)));
        p.skip_to(3);
        assert_eq!(p.current(), Some((3, 0)));
        p.done[1] = 0; // skipping never moves backwards, but a gap is found first
        p.skip_to(1);
        assert_eq!(p.current(), Some((1, 0)));
        let all = learned_through(UNITS.len());
        assert_eq!(all.current(), None);
    }

    #[test]
    fn fix_repairs_old_or_broken_saves() {
        let mut p = Progress::default();
        p.done = vec![99, 1];
        p.notebook.push(Mistake { unit: 0, item: 9999, ..Default::default() });
        p.notebook.push(Mistake { unit: 9999, item: 0, ..Default::default() });
        p.notebook.push(Mistake { unit: 0, item: 0, sentence: true, ..Default::default() });
        p.fix();
        assert_eq!(p.done.len(), UNITS.len());
        assert_eq!(p.done[0] as usize, LESSONS_PER_UNIT);
        assert_eq!(p.done[1], 1);
        assert_eq!(p.notebook.len(), 1);
    }
}
