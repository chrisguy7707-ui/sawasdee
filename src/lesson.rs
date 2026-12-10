//! Builds the exercises of a lesson from the course content.

use crate::data::{tone_marks, tone_of, Sentence, EXTRA_TOKENS, TONES, UNITS};

/// Small deterministic random generator (xorshift).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

// ---------------------------------------------------------------- words, tones, speech form

/// Switch the polite ending and "I" to the learner's chosen speech form.
pub fn adapt(tok: &'static str, female: bool) -> &'static str {
    match (tok, female) {
        ("ครับ", true) => "ค่ะ",
        ("ผม", true) => "ฉัน",
        ("ค่ะ", false) => "ครับ",
        ("ฉัน", false) => "ผม",
        _ => tok,
    }
}

/// The words of the other speech form, never offered as extra tiles.
fn other_form(female: bool) -> [&'static str; 2] {
    if female {
        ["ครับ", "ผม"]
    } else {
        ["ค่ะ", "ฉัน"]
    }
}

/// (Hangul pronunciation, tone letters) of a Thai word or sentence word.
pub fn token_info(tok: &str) -> (&'static str, &'static str) {
    for u in UNITS {
        for w in u.words {
            if w.th == tok {
                return (w.pron, w.tone);
            }
        }
    }
    for (th, pron, tone) in EXTRA_TOKENS {
        if *th == tok {
            return (pron, tone);
        }
    }
    ("", "")
}

pub fn sentence_tokens(s: &Sentence, female: bool) -> Vec<&'static str> {
    // A woman ends a question with คะ (high tone), a statement with ค่ะ (falling tone).
    let question = s.ko.last().map(|k| k.ends_with('?')).unwrap_or(false);
    let n = s.th.len();
    s.th
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let t = adapt(t, female);
            if female && question && i + 1 == n && t == "ค่ะ" {
                "คะ"
            } else {
                t
            }
        })
        .collect()
}

pub fn sentence_thai(s: &Sentence, female: bool) -> String {
    sentence_tokens(s, female).concat()
}

pub fn sentence_pron(s: &Sentence, female: bool) -> String {
    sentence_tokens(s, female).iter().map(|t| token_info(t).0).collect::<Vec<_>>().join(" ")
}

pub fn sentence_tones(s: &Sentence, female: bool) -> String {
    sentence_tokens(s, female)
        .iter()
        .map(|t| tone_marks(token_info(t).1))
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Thai sentence words that are also course words: (unit, word).
fn sentence_words(s: &Sentence, female: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for t in sentence_tokens(s, female) {
        'find: for (u, unit) in UNITS.iter().enumerate() {
            for (i, w) in unit.words.iter().enumerate() {
                if w.th == t {
                    if !out.contains(&(u, i)) {
                        out.push((u, i));
                    }
                    break 'find;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- exercise model

/// One answer card or word tile.
#[derive(Clone, Debug)]
pub struct Card {
    pub main: String,
    pub sub: String,
    /// Tone arrows shown next to the pronunciation.
    pub tones: String,
    pub thai: bool,
}

impl Card {
    pub fn thai(th: &str, pron: &str, tones: &str) -> Self {
        Card { main: th.into(), sub: pron.into(), tones: tones.into(), thai: true }
    }
    pub fn thai_word(u: usize, i: usize) -> Self {
        let w = &UNITS[u].words[i];
        Card::thai(w.th, w.pron, &tone_marks(w.tone))
    }
    pub fn token(t: &str) -> Self {
        let (pron, tone) = token_info(t);
        Card::thai(t, pron, &tone_marks(tone))
    }
    pub fn ko(text: &str) -> Self {
        Card { main: text.into(), sub: String::new(), tones: String::new(), thai: false }
    }
}

#[derive(Clone, Debug)]
pub enum Body {
    /// Pick one of the options.
    Choice { options: Vec<Card>, correct: usize },
    /// Arrange tiles into the answer. `accepted` lists every answer counted as right
    /// (the first is the main one).
    Tiles { tiles: Vec<Card>, accepted: Vec<Vec<String>>, joiner: &'static str },
    /// A study card: the learner reads/listens, then says whether they know it.
    /// `shadow`: listen and repeat aloud (no right or wrong), otherwise a flip card.
    Flash { th: String, pron: String, tones: String, ko: String, shadow: bool },
    /// Match Thai words with their Korean meanings.
    Match { left: Vec<Card>, right: Vec<Card>, right_to_left: Vec<usize> },
}

#[derive(Clone, Debug)]
pub struct Prompt {
    pub th: String,
    pub pron: String,
    pub tones: String,
}

#[derive(Clone, Debug)]
pub struct Exercise {
    pub badge: &'static str,
    pub title: String,
    /// Big Thai text shown in the prompt.
    pub prompt_thai: Option<Prompt>,
    /// Korean sentence or word shown in the prompt.
    pub prompt_ko: Option<String>,
    /// Text read aloud by the speaker button.
    pub speak: Option<String>,
    /// Only the speaker is shown (listening exercise).
    pub listen_only: bool,
    pub body: Body,
    /// The right answer, shown when the learner gets it wrong.
    pub solution: String,
    /// Thai text of the answer, read aloud after checking.
    pub solution_speak: Option<String>,
    /// Course words practised by this exercise: (unit, word). For matching, in left-card order.
    pub words: Vec<(usize, usize)>,
    /// The course sentence this exercise is about: (unit, sentence).
    pub sentence: Option<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Meaning,
    Thai,
    Listen,
    Tone,
    Match,
    Build,
    ToKorean,
    /// Flip card for a new word.
    Flash,
    /// Listen to a sentence and repeat it aloud.
    Shadow,
    /// Fill in the missing word of a sentence.
    Fill,
    /// Build a word letter by letter.
    Spell,
    /// Hear a sentence (no text) and build it from Thai tiles.
    Dictation,
}

/// Which lesson to build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LessonKind {
    Normal { unit: usize, lesson: usize },
    /// Practice with words already learned, weakest first.
    Practice,
    /// Review of questions answered wrongly before (the mistake notebook).
    Mistakes,
    /// Alphabet tab: reading drill for the Thai consonant names.
    Letters,
    /// Alphabet tab: which sound does this vowel make.
    Vowels,
    /// Alphabet tab: build a word letter by letter (words the learner already met).
    Spelling,
    /// Alphabet tab: is this consonant a mid, high or low class letter.
    ConsonantClass,
    /// Alphabet tab: which tone does this rule give.
    ToneRules,
    /// Alphabet tab: which sound does this letter make at the end of a syllable.
    Finals,
    /// Alphabet tab: read a Thai word without any help.
    Reading,
    /// Alphabet tab: read a whole sentence and pick its meaning.
    SentenceReading,
    /// Alphabet tab: read a sign.
    Signs,
    /// Alphabet tab: Thai digits.
    Digits,
    /// Alphabet tab: hear a price and pick the amount (and the other way round).
    Prices,
    /// Alphabet tab: hear a time of day (the Thai six-part day) and pick it.
    Times,
    /// Alphabet tab: hear a weekday, a date and a phone number and pick it.
    Dates,
    /// Word list: words Koreans mix up (หนาว / เย็น …): pick the one that fits the situation.
    Confusables,
    /// Placement test: four questions from each course level (기초, 초급, 중급), easiest first.
    Placement,
    /// A conversation scene (index into data::SCENES), played turn by turn.
    Scene { n: usize },
    /// Alphabet tab: tone ear training. Words that a Korean ear hears as the same (same Hangul spelling)
    /// but that differ in tone, heard without the Thai text, plus naming the tone of a heard word.
    ToneEar,
    /// Short conversation: pick the fitting reply.
    Dialogue,
}

/// What the generator needs to know about the learner.
pub struct Ctx<'a> {
    pub tts: bool,
    pub female: bool,
    /// Words to practise, most needed first (practice only).
    pub focus: &'a [(usize, usize)],
    /// Mistake notebook entries, most needed first: (unit, word or sentence index, is_sentence).
    pub mistakes: &'a [(usize, usize, bool)],
    /// Lessons finished per unit (dialogues use only what the learner has reached).
    pub done: &'a [u8],
    /// Sentences due for review, most needed first: (unit, sentence index) (practice only).
    pub sentences: &'a [(usize, usize)],
}

fn pick_options(rng: &mut Rng, u: usize, correct: usize, make: impl Fn(usize) -> Card) -> (Vec<Card>, usize) {
    let unit = &UNITS[u];
    let mut others: Vec<usize> = (0..unit.words.len()).filter(|&i| i != correct).collect();
    rng.shuffle(&mut others);
    let mut idx = vec![correct];
    idx.extend(others.into_iter().take(3));
    rng.shuffle(&mut idx);
    let pos = idx.iter().position(|&i| i == correct).unwrap_or(0);
    (idx.into_iter().map(make).collect(), pos)
}

/// Split a Thai word into written letters: a base letter with the marks that sit on it.
pub fn clusters(word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for ch in word.chars() {
        let u = ch as u32;
        let mark = u == 0x0E31 || (0x0E34..=0x0E3A).contains(&u) || (0x0E47..=0x0E4E).contains(&u);
        if mark && !out.is_empty() {
            out.last_mut().unwrap().push(ch);
        } else {
            out.push(ch.to_string());
        }
    }
    out
}

fn tone_card(code: char) -> Card {
    let t = tone_of(code).expect("tone");
    Card { main: format!("{}  {}", t.mark, t.name), sub: t.how.into(), tones: String::new(), thai: false }
}

/// Every answer counted as right for a Thai sentence: the polite ending and "I" may be left out.
fn thai_accepted(tokens: &[&'static str]) -> Vec<Vec<String>> {
    let base: Vec<String> = tokens.iter().map(|t| t.to_string()).collect();
    let mut out = vec![base.clone()];
    let polite = |t: &str| t == "ครับ" || t == "ค่ะ" || t == "คะ";
    let pronoun = |t: &str| t == "ผม" || t == "ฉัน";
    let mut variants = Vec::new();
    if base.len() > 2 && base.last().map(|t| polite(t)).unwrap_or(false) {
        variants.push(base[..base.len() - 1].to_vec());
    }
    if base.len() > 2 && pronoun(&base[0]) {
        variants.push(base[1..].to_vec());
        if polite(base.last().unwrap()) && base.len() > 3 {
            variants.push(base[1..base.len() - 1].to_vec());
        }
    }
    for v in variants {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// Every answer counted as right for a Korean sentence: listed word orders, and "저는" may be left out.
fn korean_accepted(s: &Sentence) -> Vec<Vec<String>> {
    let mut forms: Vec<Vec<String>> = vec![s.ko.iter().map(|t| t.to_string()).collect()];
    for a in s.alts {
        forms.push(a.iter().map(|t| t.to_string()).collect());
    }
    let mut out = forms.clone();
    for f in &forms {
        if f.len() > 2 && f[0] == "저는" {
            let v = f[1..].to_vec();
            if !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

fn make(rng: &mut Rng, kind: Kind, u: usize, word: usize, sent: usize, pool: &[(usize, usize)], ctx: &Ctx) -> Exercise {
    let unit = &UNITS[u];
    let female = ctx.female;
    let mut kind = if kind == Kind::Listen && !ctx.tts { Kind::Meaning } else { kind };
    if kind == Kind::Tone && unit.words[word].tone.chars().count() != 1 {
        kind = Kind::Meaning;
    }
    if kind == Kind::Spell {
        let n = clusters(unit.words[word].th).len();
        if !(2..=7).contains(&n) {
            kind = Kind::Thai;
        }
    }
    if kind == Kind::Fill && unit.sentences[sent].th.len() < 3 {
        kind = Kind::Build;
    }
    if kind == Kind::Dictation && !ctx.tts {
        kind = Kind::Build;
    }
    match kind {
        Kind::Meaning => {
            let wd = &unit.words[word];
            let (options, correct) = pick_options(rng, u, word, |i| Card::ko(unit.words[i].ko));
            Exercise {
                badge: "새 단어",
                title: "이 단어의 뜻은 무엇일까요?".into(),
                prompt_thai: Some(Prompt { th: wd.th.into(), pron: wd.pron.into(), tones: tone_marks(wd.tone) }),
                prompt_ko: None,
                speak: Some(wd.th.into()),
                listen_only: false,
                body: Body::Choice { options, correct },
                solution: format!("{} = {}", wd.th, wd.ko),
                solution_speak: None,
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Thai => {
            let wd = &unit.words[word];
            let (options, correct) = pick_options(rng, u, word, |i| Card::thai_word(u, i));
            Exercise {
                badge: "단어",
                title: format!("“{}”은(는) 태국어로?", wd.ko),
                prompt_thai: None,
                prompt_ko: None,
                speak: None,
                listen_only: false,
                body: Body::Choice { options, correct },
                solution: format!("{} ({} {})", wd.th, wd.pron, tone_marks(wd.tone)),
                solution_speak: Some(wd.th.into()),
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Listen => {
            let wd = &unit.words[word];
            let (options, correct) = pick_options(rng, u, word, |i| Card::thai(unit.words[i].th, "", ""));
            Exercise {
                badge: "듣기",
                title: "들리는 단어를 고르세요".into(),
                prompt_thai: None,
                prompt_ko: None,
                speak: Some(wd.th.into()),
                listen_only: true,
                body: Body::Choice { options, correct },
                solution: format!("{} ({} {}) — {}", wd.th, wd.pron, tone_marks(wd.tone), wd.ko),
                solution_speak: None,
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Flash => {
            let wd = &unit.words[word];
            Exercise {
                badge: "단어 카드",
                title: "카드를 눌러 뜻을 확인하세요".into(),
                prompt_thai: None,
                prompt_ko: None,
                speak: Some(wd.th.into()),
                listen_only: false,
                body: Body::Flash { th: wd.th.into(), pron: wd.pron.into(), tones: tone_marks(wd.tone), ko: wd.ko.into(), shadow: false },
                solution: format!("{} = {}", wd.th, wd.ko),
                solution_speak: None,
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Shadow => {
            let s = &unit.sentences[sent];
            Exercise {
                badge: "따라 말하기",
                title: "듣고 소리 내어 따라 해 보세요".into(),
                prompt_thai: None,
                prompt_ko: None,
                speak: Some(sentence_thai(s, female)),
                listen_only: false,
                body: Body::Flash {
                    th: sentence_thai(s, female),
                    pron: sentence_pron(s, female),
                    tones: sentence_tones(s, female),
                    ko: s.korean(),
                    shadow: true,
                },
                solution: format!("{} ({})", sentence_thai(s, female), sentence_pron(s, female)),
                solution_speak: None,
                words: sentence_words(s, female),
                sentence: Some((u, sent)),
            }
        }
        Kind::Fill => {
            let s = &unit.sentences[sent];
            let tokens = sentence_tokens(s, female);
            let candidates: Vec<usize> = (0..tokens.len()).filter(|&i| tokens[i] != "ครับ" && tokens[i] != "ค่ะ" && tokens[i] != "คะ").collect();
            let blank = candidates[rng.below(candidates.len())];
            let correct_tok = tokens[blank];
            let shown: Vec<String> = tokens.iter().enumerate().map(|(i, t)| if i == blank { "＿＿＿".to_string() } else { t.to_string() }).collect();
            let avoid = other_form(female);
            let mut pool_t: Vec<&'static str> = unit
                .words
                .iter()
                .map(|w| w.th)
                .filter(|t| !tokens.contains(t) && !avoid.contains(t) && *t != "ครับ" && *t != "ค่ะ" && *t != "คะ")
                .collect();
            rng.shuffle(&mut pool_t);
            let mut opts: Vec<&'static str> = vec![correct_tok];
            opts.extend(pool_t.into_iter().take(3));
            rng.shuffle(&mut opts);
            let correct = opts.iter().position(|t| *t == correct_tok).unwrap_or(0);
            Exercise {
                badge: "빈칸 채우기",
                title: "빈칸에 들어갈 말은?".into(),
                prompt_thai: Some(Prompt { th: shown.concat(), pron: s.korean(), tones: String::new() }),
                prompt_ko: None,
                speak: Some(sentence_thai(s, female)),
                listen_only: false,
                body: Body::Choice { options: opts.into_iter().map(Card::token).collect(), correct },
                solution: format!("{} ({})", sentence_thai(s, female), sentence_pron(s, female)),
                solution_speak: Some(sentence_thai(s, female)),
                words: sentence_words(s, female),
                sentence: Some((u, sent)),
            }
        }
        Kind::Spell => {
            let wd = &unit.words[word];
            let letters = clusters(wd.th);
            let mut tiles: Vec<Card> = letters.iter().map(|l| Card::thai(l, "", "")).collect();
            rng.shuffle(&mut tiles);
            Exercise {
                badge: "글자 맞추기",
                title: "글자를 순서대로 눌러 단어를 만드세요".into(),
                prompt_thai: None,
                prompt_ko: Some(format!("{}  ({})", wd.ko, wd.pron)),
                speak: Some(wd.th.into()),
                listen_only: false,
                body: Body::Tiles { tiles, accepted: vec![letters], joiner: "" },
                solution: format!("{} ({} {})", wd.th, wd.pron, tone_marks(wd.tone)),
                solution_speak: Some(wd.th.into()),
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Tone => {
            let wd = &unit.words[word];
            let code = wd.tone.chars().next().unwrap_or('M');
            let mut codes: Vec<char> = TONES.iter().map(|t| t.code).filter(|c| *c != code).collect();
            rng.shuffle(&mut codes);
            codes.truncate(3);
            codes.push(code);
            rng.shuffle(&mut codes);
            let correct = codes.iter().position(|c| *c == code).unwrap_or(0);
            let t = tone_of(code).expect("tone");
            Exercise {
                badge: "성조",
                title: "이 단어는 어떤 성조일까요?".into(),
                prompt_thai: Some(Prompt { th: wd.th.into(), pron: wd.pron.into(), tones: String::new() }),
                prompt_ko: None,
                speak: Some(wd.th.into()),
                listen_only: false,
                body: Body::Choice { options: codes.into_iter().map(tone_card).collect(), correct },
                solution: format!("{} ({}) = {} {} · {}", wd.th, wd.ko, t.mark, t.name, t.how),
                solution_speak: None,
                words: vec![(u, word)],
                sentence: None,
            }
        }
        Kind::Match => {
            let mut list: Vec<(usize, usize)> = pool.to_vec();
            rng.shuffle(&mut list);
            list.truncate(5);
            // Fill up from the unit if the pool is small.
            let mut extra: Vec<usize> = (0..unit.words.len()).collect();
            rng.shuffle(&mut extra);
            for i in extra {
                if list.len() >= 5 {
                    break;
                }
                if !list.contains(&(u, i)) {
                    list.push((u, i));
                }
            }
            let left: Vec<Card> = list.iter().map(|&(a, b)| Card::thai_word(a, b)).collect();
            let mut order: Vec<usize> = (0..list.len()).collect();
            rng.shuffle(&mut order);
            let right: Vec<Card> = order.iter().map(|&k| Card::ko(UNITS[list[k].0].words[list[k].1].ko)).collect();
            Exercise {
                badge: "짝 맞추기",
                title: "짝을 맞춰 보세요".into(),
                prompt_thai: None,
                prompt_ko: None,
                speak: None,
                listen_only: false,
                body: Body::Match { left, right, right_to_left: order },
                solution: String::new(),
                solution_speak: None,
                words: list,
                sentence: None,
            }
        }
        Kind::Build | Kind::Dictation => {
            let dictation = kind == Kind::Dictation;
            let s = &unit.sentences[sent];
            let tokens = sentence_tokens(s, female);
            let avoid = other_form(female);
            // Extra tiles: words of this unit that are not in the answer and not the other speech form.
            let mut pool_t: Vec<&'static str> = unit
                .words
                .iter()
                .map(|w| w.th)
                .filter(|t| !tokens.contains(t) && !avoid.contains(t) && *t != "ครับ" && *t != "ค่ะ" && *t != "คะ")
                .collect();
            rng.shuffle(&mut pool_t);
            let extra = if tokens.len() <= 2 { 3 } else { 2 };
            let mut tiles: Vec<Card> = tokens.iter().map(|t| Card::token(t)).collect();
            for t in pool_t.into_iter().take(extra) {
                tiles.push(Card::token(t));
            }
            rng.shuffle(&mut tiles);
            Exercise {
                badge: if dictation { "받아쓰기" } else { "문장 만들기" },
                title: if dictation { "들은 문장을 태국어로 만들어 보세요".into() } else { "태국어로 옮겨 보세요".into() },
                prompt_thai: None,
                prompt_ko: if dictation { None } else { Some(s.korean()) },
                speak: if dictation { Some(sentence_thai(s, female)) } else { None },
                listen_only: dictation,
                body: Body::Tiles { tiles, accepted: thai_accepted(&tokens), joiner: "" },
                solution: if dictation {
                    format!("{} ({}) = {}", sentence_thai(s, female), sentence_pron(s, female), s.korean())
                } else {
                    format!("{} ({})", sentence_thai(s, female), sentence_pron(s, female))
                },
                solution_speak: Some(sentence_thai(s, female)),
                words: sentence_words(s, female),
                sentence: Some((u, sent)),
            }
        }
        Kind::ToKorean => {
            let s = &unit.sentences[sent];
            let accepted = korean_accepted(s);
            let mut pool_t: Vec<&str> = Vec::new();
            for (i, other) in unit.sentences.iter().enumerate() {
                if i != sent {
                    for t in other.ko {
                        if !s.ko.contains(t) && !pool_t.contains(t) {
                            pool_t.push(t);
                        }
                    }
                }
            }
            rng.shuffle(&mut pool_t);
            let mut tiles: Vec<Card> = s.ko.iter().map(|t| Card::ko(t)).collect();
            for t in pool_t.into_iter().take(3) {
                tiles.push(Card::ko(t));
            }
            rng.shuffle(&mut tiles);
            Exercise {
                badge: "문장 해석",
                title: "이 문장을 한국어로 옮겨 보세요".into(),
                prompt_thai: Some(Prompt { th: sentence_thai(s, female), pron: sentence_pron(s, female), tones: sentence_tones(s, female) }),
                prompt_ko: None,
                speak: Some(sentence_thai(s, female)),
                listen_only: false,
                body: Body::Tiles { tiles, accepted, joiner: " " },
                solution: s.korean(),
                solution_speak: None,
                words: sentence_words(s, female),
                sentence: Some((u, sent)),
            }
        }
    }
}

/// Build the exercises for a lesson.
pub fn build(kind: LessonKind, rng: &mut Rng, ctx: &Ctx) -> Vec<Exercise> {
    let mut out = Vec::new();
    match kind {
        LessonKind::Normal { unit, lesson } => {
            let u = &UNITS[unit];
            let nw = u.words.len();
            let ns = u.sentences.len();
            use Kind::*;
            let last = ns - 1;
            let (words, sents, plan): (Vec<usize>, Vec<usize>, Vec<Kind>) = if nw > 10 {
                // Units with 15 words: three lessons of five new words, then a mixed review and the unit review.
                match lesson {
                    0 => (
                        (0..5).collect(),
                        vec![0, 1.min(last)],
                        vec![Flash, Flash, Flash, Flash, Flash, Meaning, Meaning, Thai, Listen, Tone, Thai, Match, Fill, Build],
                    ),
                    1 => (
                        (5..10).collect(),
                        vec![1.min(last), 2.min(last)],
                        vec![Flash, Flash, Flash, Flash, Flash, Meaning, Thai, Listen, Tone, Meaning, Match, Fill, Build, Shadow, ToKorean],
                    ),
                    2 => (
                        (10..nw).collect(),
                        vec![3.min(last), 4.min(last), 5.min(last)],
                        vec![Flash, Flash, Flash, Flash, Flash, Meaning, Thai, Listen, Tone, Meaning, Match, Fill, Build, Shadow, ToKorean],
                    ),
                    3 => (
                        (0..nw).collect(),
                        (0..ns).collect(),
                        vec![Thai, Listen, Meaning, Build, Tone, Fill, ToKorean, Shadow, Match, Listen, Dictation, Meaning, Fill, Shadow],
                    ),
                    _ => (
                        (0..nw).collect(),
                        (0..ns).collect(),
                        vec![Meaning, Fill, Listen, ToKorean, Tone, Thai, Match, Build, Shadow, Listen, ToKorean, Tone, Fill, Dictation, Meaning, Thai, Match],
                    ),
                }
            } else {
                match lesson {
                0 => (
                    (0..5.min(nw)).collect(),
                    vec![0, 1.min(ns - 1)],
                    vec![Flash, Flash, Flash, Flash, Flash, Meaning, Meaning, Thai, Listen, Tone, Thai, Match, Fill, Build],
                ),
                1 => (
                    (5.min(nw)..nw).collect(),
                    vec![1.min(ns - 1), 2.min(ns - 1)],
                    vec![Flash, Flash, Flash, Flash, Flash, Meaning, Thai, Listen, Tone, Meaning, Match, Fill, Build, Shadow, ToKorean],
                ),
                2 => ((0..nw).collect(), (0..ns.min(4)).collect(), vec![Thai, Listen, Meaning, Build, Tone, Fill, ToKorean, Shadow, Match, Listen]),
                3 => ((0..nw).collect(), (0..ns).collect(), vec![Build, Shadow, ToKorean, Fill, Listen, Meaning, Dictation, Match, Fill, Thai, Shadow]),
                _ => (
                    (0..nw).collect(),
                    (0..ns).collect(),
                    vec![Meaning, Fill, Listen, ToKorean, Tone, Thai, Match, Build, Shadow, Listen, ToKorean, Tone, Fill, Dictation, Meaning],
                ),
                }
            };
            let pool: Vec<(usize, usize)> = words.iter().map(|&i| (unit, i)).collect();
            // Tone questions use one-syllable words from this lesson (or the unit).
            let mut tone_words: Vec<usize> = words.iter().copied().filter(|&i| u.words[i].tone.chars().count() == 1).collect();
            if tone_words.is_empty() {
                tone_words = (0..nw).filter(|&i| u.words[i].tone.chars().count() == 1).collect();
            }
            rng.shuffle(&mut tone_words);
            let mut wq = words.clone();
            rng.shuffle(&mut wq);
            let mut sq = sents.clone();
            rng.shuffle(&mut sq);
            let (mut wi, mut si, mut ti, mut fi) = (0usize, 0usize, 0usize, 0usize);
            for k in plan {
                let mut word = wq[wi % wq.len()];
                let sent = sq[si % sq.len()];
                match k {
                    Build | ToKorean | Shadow | Fill | Dictation => si += 1,
                    Flash => {
                        word = words[fi % words.len()];
                        fi += 1;
                    }
                    Spell => wi += 1,
                    Match => {}
                    Tone => {
                        if !tone_words.is_empty() {
                            word = tone_words[ti % tone_words.len()];
                        }
                        ti += 1;
                    }
                    _ => wi += 1,
                }
                // Korean tile exercise needs at least two Korean tiles.
                let k = if k == ToKorean && u.sentences[sent].ko.len() < 2 { Build } else { k };
                out.push(make(rng, k, unit, word, sent, &pool, ctx));
            }
            // the unit review ends with the unit's own conversation, turn by turn
            if lesson == crate::data::LESSONS_PER_UNIT - 1 {
                if let Some(sn) = crate::data::SCENES.iter().position(|sc| sc.unit == Some(unit)) {
                    out.extend(scene_exercises(sn, rng, ctx));
                }
            }
        }
        LessonKind::Letters => {
            // Every letter still in use (the two obsolete ones are left out).
            let pool: Vec<&crate::data::Consonant> = crate::data::all_consonants().filter(|c| !crate::data::is_obsolete(c.letter)).collect();
            let mut idx: Vec<usize> = (0..pool.len()).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let c = pool[i];
                let mut others: Vec<usize> = (0..pool.len()).filter(|&j| j != i && pool[j].name_pron != c.name_pron).collect();
                rng.shuffle(&mut others);
                // Several letters share one Korean name (e.g. ท and ถ): never show the same choice twice.
                let mut seen = vec![format!("{}  ({})", c.name_pron, c.sound)];
                others.retain(|&j| {
                    let t = format!("{}  ({})", pool[j].name_pron, pool[j].sound);
                    if seen.contains(&t) {
                        false
                    } else {
                        seen.push(t);
                        true
                    }
                });
                let mut opts: Vec<usize> = vec![i];
                opts.extend(others.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == i).unwrap_or(0);
                out.push(Exercise {
                    badge: "글자 읽기",
                    title: "이 글자의 이름은?".into(),
                    prompt_thai: Some(Prompt { th: c.letter.to_string(), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: Some(c.name.to_string()),
                    listen_only: false,
                    body: Body::Choice {
                        options: opts.iter().map(|&j| Card::ko(&format!("{}  ({})", pool[j].name_pron, pool[j].sound))).collect(),
                        correct,
                    },
                    solution: format!("{} = {}  ({}) · {}", c.letter, c.name_pron, c.sound, c.meaning),
                    solution_speak: Some(c.name.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Vowels => {
            let n = crate::data::VOWELS.len();
            let mut idx: Vec<usize> = (0..n).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let v = &crate::data::VOWELS[i];
                let mut others: Vec<usize> = (0..n).filter(|&j| j != i && crate::data::VOWELS[j].sound != v.sound).collect();
                rng.shuffle(&mut others);
                let mut opts: Vec<usize> = vec![i];
                opts.extend(others.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == i).unwrap_or(0);
                out.push(Exercise {
                    badge: "모음",
                    title: "이 모음은 어떤 소리일까요?".into(),
                    prompt_thai: Some(Prompt { th: v.form.to_string(), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: Some(v.example.to_string()),
                    listen_only: false,
                    body: Body::Choice {
                        options: opts.iter().map(|&j| Card::ko(crate::data::VOWELS[j].sound)).collect(),
                        correct,
                    },
                    solution: format!("{} = {} · 예: {} ({})", v.form, v.sound, v.example, v.example_pron),
                    solution_speak: Some(v.example.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Spelling => {
            // Words the learner has met (weakest first); at the start, words of the first units.
            let mut pool: Vec<(usize, usize)> = ctx.focus.to_vec();
            if pool.len() < 10 {
                for u in 0..UNITS.len().min(3) {
                    for i in 0..UNITS[u].words.len() {
                        if !pool.contains(&(u, i)) {
                            pool.push((u, i));
                        }
                    }
                }
            }
            // Only words that split into 2 to 7 letter groups make a good puzzle.
            pool.retain(|&(u, i)| (2..=7).contains(&clusters(UNITS[u].words[i].th).len()));
            let mut uniq: Vec<(usize, usize)> = Vec::new();
            for &(u, i) in &pool {
                if !uniq.iter().any(|&(a, b)| UNITS[a].words[b].th == UNITS[u].words[i].th) {
                    uniq.push((u, i));
                }
            }
            rng.shuffle(&mut uniq);
            for &(u, i) in uniq.iter().take(10) {
                out.push(make(rng, Kind::Spell, u, i, 0, &[], ctx));
            }
        }
        LessonKind::ConsonantClass => {
            let pool: Vec<&crate::data::Consonant> = crate::data::all_consonants().filter(|c| !crate::data::is_obsolete(c.letter)).collect();
            let mut idx: Vec<usize> = (0..pool.len()).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let c = pool[i];
                out.push(Exercise {
                    badge: "자음 계급",
                    title: "이 자음은 어떤 계급일까요?".into(),
                    prompt_thai: Some(Prompt { th: c.letter.to_string(), pron: c.name_pron.to_string(), tones: String::new() }),
                    prompt_ko: None,
                    speak: Some(c.name.to_string()),
                    listen_only: false,
                    body: Body::Choice { options: (0..3u8).map(|k| Card::ko(crate::data::class_name(k))).collect(), correct: c.class as usize },
                    solution: format!("{} = {} ({})", c.letter, crate::data::class_name(c.class), c.name_pron),
                    solution_speak: Some(c.name.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::ToneRules => {
            let mut idx: Vec<usize> = (0..crate::data::TONE_RULES.len()).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let r = &crate::data::TONE_RULES[i];
                let correct = TONES.iter().position(|t| t.code == r.tone).unwrap_or(0);
                out.push(Exercise {
                    badge: "성조 규칙",
                    title: "이 조건이면 성조는?".into(),
                    prompt_thai: None,
                    prompt_ko: Some(format!("{} + {}", crate::data::class_name(r.class), r.when)),
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: TONES.iter().map(|t| Card::ko(&format!("{} {}", t.mark, t.name))).collect(), correct },
                    solution: format!("{} {} · 예: {} ({})", tone_of(r.tone).map(|t| t.mark).unwrap_or(""), tone_of(r.tone).map(|t| t.name).unwrap_or(""), r.example, r.example_pron),
                    solution_speak: Some(r.example.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Finals => {
            let mut letters: Vec<&'static str> = crate::data::FINALS.iter().flat_map(|f| f.letters.split_whitespace()).collect();
            letters.retain(|l| !crate::data::is_obsolete(l));
            rng.shuffle(&mut letters);
            for &l in letters.iter().take(10) {
                let Some(fi) = crate::data::final_index(l) else { continue };
                let f = &crate::data::FINALS[fi];
                let name = crate::data::all_consonants().find(|c| c.letter == l);
                let mut others: Vec<usize> = (0..crate::data::FINALS.len()).filter(|&j| j != fi).collect();
                rng.shuffle(&mut others);
                let mut opts: Vec<usize> = vec![fi];
                opts.extend(others.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == fi).unwrap_or(0);
                out.push(Exercise {
                    badge: "받침",
                    title: "이 글자가 받침이면 어떤 소리일까요?".into(),
                    prompt_thai: Some(Prompt { th: l.to_string(), pron: name.map(|c| c.name_pron.to_string()).unwrap_or_default(), tones: String::new() }),
                    prompt_ko: None,
                    speak: name.map(|c| c.name.to_string()),
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|&j| Card::ko(crate::data::FINALS[j].sound)).collect(), correct },
                    solution: format!("{} → {} 받침 · 예: {} ({})", l, f.sound, f.example, f.example_pron),
                    solution_speak: Some(f.example.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Reading => {
            // Words the learner has met (weakest first); at the start, words of the first units.
            let mut pool: Vec<(usize, usize)> = ctx.focus.to_vec();
            if pool.len() < 10 {
                for u in 0..UNITS.len().min(4) {
                    for i in 0..UNITS[u].words.len() {
                        if !pool.contains(&(u, i)) {
                            pool.push((u, i));
                        }
                    }
                }
            }
            let mut uniq: Vec<(usize, usize)> = Vec::new();
            for &(u, i) in &pool {
                let w = &UNITS[u].words[i];
                // Words with only a one-letter-wide sound make dull questions.
                if w.th.chars().count() >= 2 && !uniq.iter().any(|&(a, b)| UNITS[a].words[b].th == w.th) {
                    uniq.push((u, i));
                }
            }
            rng.shuffle(&mut uniq);
            let all: Vec<(usize, usize)> = (0..UNITS.len()).flat_map(|u| (0..UNITS[u].words.len()).map(move |i| (u, i))).collect();
            for &(u, i) in uniq.iter().take(10) {
                let w = &UNITS[u].words[i];
                let len = w.pron.chars().count();
                // Wrong answers: other words that sound about as long, so the length gives nothing away.
                let mut near: Vec<usize> = (0..all.len())
                    .filter(|&k| {
                        let o = &UNITS[all[k].0].words[all[k].1];
                        o.pron != w.pron && o.pron.chars().count().abs_diff(len) <= 1
                    })
                    .collect();
                rng.shuffle(&mut near);
                let mut prons: Vec<&str> = vec![w.pron];
                for k in near {
                    let o = &UNITS[all[k].0].words[all[k].1];
                    if !prons.contains(&o.pron) {
                        prons.push(o.pron);
                    }
                    if prons.len() == 4 {
                        break;
                    }
                }
                rng.shuffle(&mut prons);
                let correct = prons.iter().position(|&p| p == w.pron).unwrap_or(0);
                out.push(Exercise {
                    badge: "읽기",
                    title: "이 단어는 어떻게 읽을까요?".into(),
                    prompt_thai: Some(Prompt { th: w.th.to_string(), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: prons.iter().map(|p| Card::ko(p)).collect(), correct },
                    solution: format!("{} = {} · {}", w.th, w.pron, w.ko),
                    solution_speak: Some(w.th.to_string()),
                    words: vec![(u, i)],
                    sentence: None,
                });
            }
        }
        LessonKind::ToneEar => {
            // Groups of words with the same Hangul spelling but different tones (ข้าว 밥 / ขาว 흰색 …),
            // one word per tone in each group.
            let mut by_pron: std::collections::BTreeMap<&str, Vec<(usize, usize)>> = std::collections::BTreeMap::new();
            for (u, unit) in UNITS.iter().enumerate() {
                for (i, w) in unit.words.iter().enumerate() {
                    let list = by_pron.entry(w.pron).or_default();
                    if !list.iter().any(|&(a, b)| UNITS[a].words[b].tone == w.tone) {
                        list.push((u, i));
                    }
                }
            }
            let mut groups: Vec<Vec<(usize, usize)>> = by_pron.into_values().filter(|g| g.len() >= 2).collect();
            rng.shuffle(&mut groups);
            let mut list: Vec<Exercise> = Vec::new();
            for g in groups.iter().take(6) {
                let mut opts = g.clone();
                rng.shuffle(&mut opts);
                opts.truncate(3);
                let correct = rng.below(opts.len());
                let (u, i) = opts[correct];
                let w = &UNITS[u].words[i];
                list.push(Exercise {
                    badge: "성조 듣기",
                    title: if ctx.tts { "들린 단어는 어느 쪽일까요?".into() } else { format!("“{}”은(는) 어느 쪽일까요?", w.ko) },
                    prompt_thai: None,
                    prompt_ko: None,
                    speak: Some(w.th.into()),
                    listen_only: ctx.tts,
                    body: Body::Choice { options: opts.iter().map(|&(a, b)| Card::thai_word(a, b)).collect(), correct },
                    solution: format!("{} {} {} = {}", w.th, w.pron, tone_marks(w.tone), w.ko),
                    solution_speak: None,
                    words: vec![],
                    sentence: None,
                });
            }
            // Name the tone of a one-syllable word heard without its spelling.
            let mut singles: Vec<(usize, usize)> = UNITS
                .iter()
                .enumerate()
                .flat_map(|(u, unit)| (0..unit.words.len()).map(move |i| (u, i)))
                .filter(|&(u, i)| UNITS[u].words[i].tone.chars().count() == 1 && !UNITS[u].words[i].th.contains(' '))
                .collect();
            rng.shuffle(&mut singles);
            for &(u, i) in singles.iter().take(8 - list.len()) {
                let w = &UNITS[u].words[i];
                let code = w.tone.chars().next().unwrap_or('M');
                let mut codes: Vec<char> = TONES.iter().map(|t| t.code).filter(|c| *c != code).collect();
                rng.shuffle(&mut codes);
                codes.truncate(3);
                codes.push(code);
                rng.shuffle(&mut codes);
                let correct = codes.iter().position(|c| *c == code).unwrap_or(0);
                let t = tone_of(code).expect("tone");
                list.push(Exercise {
                    badge: "성조 듣기",
                    title: if ctx.tts { "들린 소리는 어떤 성조일까요?".into() } else { "이 단어는 어떤 성조일까요?".into() },
                    prompt_thai: if ctx.tts { None } else { Some(Prompt { th: w.th.into(), pron: w.pron.into(), tones: String::new() }) },
                    prompt_ko: None,
                    speak: Some(w.th.into()),
                    listen_only: ctx.tts,
                    body: Body::Choice { options: codes.into_iter().map(tone_card).collect(), correct },
                    solution: format!("{} {} ({}) = {} {}", w.th, w.pron, w.ko, t.mark, t.name),
                    solution_speak: None,
                    words: vec![],
                    sentence: None,
                });
            }
            rng.shuffle(&mut list);
            out.extend(list);
            // Finish by saying two of the look-alike words yourself: with recording, the pitch
            // curve shows whether the voice goes up, down or stays level like the native speaker's.
            for g in groups.iter().take(2) {
                let (u, i) = g[rng.below(g.len())];
                let w = &UNITS[u].words[i];
                let names: Vec<&str> = w.tone.chars().filter_map(tone_of).map(|t| t.name).collect();
                out.push(Exercise {
                    badge: "성조 따라 말하기",
                    title: "성조를 살려 따라 말해 보세요".into(),
                    prompt_thai: None,
                    prompt_ko: None,
                    speak: Some(w.th.into()),
                    listen_only: false,
                    body: Body::Flash { th: w.th.into(), pron: w.pron.into(), tones: tone_marks(w.tone), ko: format!("{} · {}", w.ko, names.join(" ")), shadow: true },
                    solution: format!("{} {} {} = {}", w.th, w.pron, tone_marks(w.tone), w.ko),
                    solution_speak: None,
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Digits => {
            let n = crate::data::DIGITS.len();
            let mut idx: Vec<usize> = (0..n).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let d = &crate::data::DIGITS[i];
                let mut others: Vec<usize> = (0..n).filter(|&j| j != i).collect();
                rng.shuffle(&mut others);
                let mut opts: Vec<usize> = vec![i];
                opts.extend(others.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == i).unwrap_or(0);
                out.push(Exercise {
                    badge: "태국 숫자",
                    title: "이 숫자는 얼마일까요?".into(),
                    prompt_thai: Some(Prompt { th: d.glyph.to_string(), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|&j| Card::ko(crate::data::DIGITS[j].arabic)).collect(), correct },
                    solution: format!("{} = {} · {} ({})", d.glyph, d.arabic, d.name, d.pron),
                    solution_speak: Some(d.name.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Signs => {
            let n = crate::data::SIGNS.len();
            let mut idx: Vec<usize> = (0..n).collect();
            rng.shuffle(&mut idx);
            for &i in idx.iter().take(10) {
                let sg = &crate::data::SIGNS[i];
                let mut others: Vec<usize> = (0..n).filter(|&j| j != i && crate::data::SIGNS[j].ko != sg.ko).collect();
                rng.shuffle(&mut others);
                let mut opts: Vec<usize> = vec![i];
                opts.extend(others.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == i).unwrap_or(0);
                out.push(Exercise {
                    badge: "표지판",
                    title: "이 표지판은 무슨 뜻일까요?".into(),
                    prompt_thai: Some(Prompt { th: sg.th.to_string(), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|&j| Card::ko(crate::data::SIGNS[j].ko)).collect(), correct },
                    solution: format!("{} ({}) = {}", sg.th, sg.pron, sg.ko),
                    solution_speak: Some(sg.th.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::SentenceReading => {
            // Sentences from the units the learner has reached; at the start, the first units.
            let mut units: Vec<usize> = ctx.focus.iter().map(|&(u, _)| u).collect();
            units.sort_unstable();
            units.dedup();
            for u in 0..UNITS.len().min(4) {
                if !units.contains(&u) {
                    units.push(u);
                }
            }
            let mut pool: Vec<(usize, usize)> = Vec::new();
            for &u in &units {
                for i in 0..UNITS[u].sentences.len() {
                    // Skip one-word sentences and sentences with a Korean meaning shared by another.
                    if UNITS[u].sentences[i].th.len() >= 2 {
                        pool.push((u, i));
                    }
                }
            }
            rng.shuffle(&mut pool);
            let meanings: Vec<String> = pool.iter().map(|&(u, i)| UNITS[u].sentences[i].korean()).collect();
            for (k, &(u, i)) in pool.iter().take(10).enumerate() {
                let sent = &UNITS[u].sentences[i];
                let right = meanings[k].clone();
                let mut wrong: Vec<String> = Vec::new();
                for m in meanings.iter().skip(10).chain(meanings.iter().take(10)) {
                    if *m != right && !wrong.contains(m) {
                        wrong.push(m.clone());
                    }
                    if wrong.len() == 3 {
                        break;
                    }
                }
                if wrong.len() < 3 {
                    continue;
                }
                let mut opts: Vec<String> = vec![right.clone()];
                opts.extend(wrong);
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|o| *o == right).unwrap_or(0);
                out.push(Exercise {
                    badge: "문장 읽기",
                    title: "이 문장은 무슨 뜻일까요?".into(),
                    prompt_thai: Some(Prompt { th: sentence_thai(sent, ctx.female), pron: String::new(), tones: String::new() }),
                    prompt_ko: None,
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|o| Card::ko(o)).collect(), correct },
                    solution: format!("{} = {} · {}", sentence_thai(sent, ctx.female), sentence_pron(sent, ctx.female), right),
                    solution_speak: Some(sentence_thai(sent, ctx.female)),
                    words: vec![],
                    sentence: Some((u, i)),
                });
            }
        }
        LessonKind::Prices => {
            let prices = crate::data::PRICES;
            let mut order: Vec<usize> = (0..prices.len()).collect();
            rng.shuffle(&mut order);
            for (k, &i) in order.iter().take(10).enumerate() {
                let n = prices[i];
                // the nearest prices are the easiest to mix up (300 / 350 / 400)
                let mut near: Vec<u32> = prices.iter().copied().filter(|&p| p != n).collect();
                near.sort_by(|a, b| ((*a as f32 / n as f32).ln().abs()).partial_cmp(&((*b as f32 / n as f32).ln().abs())).unwrap_or(std::cmp::Ordering::Equal));
                near.truncate(5);
                rng.shuffle(&mut near);
                let mut opts: Vec<u32> = vec![n];
                opts.extend(near.into_iter().take(3));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&p| p == n).unwrap_or(0);
                let (th, pron, tones) = thai_price(n);
                let reverse = k >= 8; // the last two: see the amount, pick the Thai
                out.push(if reverse {
                    Exercise {
                        badge: "가격 듣기",
                        title: "태국어로 어떻게 말할까요?".into(),
                        prompt_thai: None,
                        prompt_ko: Some(baht_ko(n)),
                        speak: None,
                        listen_only: false,
                        body: Body::Choice {
                            options: opts.iter().map(|&p| { let (a, b, c) = thai_price(p); Card::thai(&a, &b, &c) }).collect(),
                            correct,
                        },
                        solution: format!("{} = {} ({})", baht_ko(n), th, pron),
                        solution_speak: Some(th.clone()),
                        words: vec![],
                        sentence: None,
                    }
                } else {
                    Exercise {
                        badge: "가격 듣기",
                        title: if ctx.tts { "얼마라고 했을까요?".into() } else { "얼마일까요?".into() },
                        prompt_thai: if ctx.tts { None } else { Some(Prompt { th: th.clone(), pron: pron.clone(), tones: tones.clone() }) },
                        prompt_ko: None,
                        speak: Some(th.clone()),
                        listen_only: ctx.tts,
                        body: Body::Choice { options: opts.iter().map(|&p| Card::ko(&baht_ko(p))).collect(), correct },
                        solution: format!("{} {} = {}", th, pron, baht_ko(n)),
                        solution_speak: None,
                        words: vec![],
                        sentence: None,
                    }
                });
            }
        }
        LessonKind::Times => {
            let times = crate::data::TIMES;
            let say = |i: usize| -> (String, String, String) {
                let toks = times[i].0;
                let th: String = toks.concat();
                let pron: Vec<&str> = toks.iter().map(|t| token_info(t).0).collect();
                let tones: Vec<String> = toks.iter().map(|t| tone_marks(token_info(t).1)).collect();
                (th, pron.join(" "), tones.join(" "))
            };
            let mut order: Vec<usize> = (0..times.len()).collect();
            rng.shuffle(&mut order);
            for (k, &i) in order.iter().take(10).enumerate() {
                // wrong choices that share words with the answer (บ่ายสองโมง / สองทุ่ม / บ่ายสามโมง)
                let mut others: Vec<(usize, usize)> = (0..times.len())
                    .filter(|&j| j != i)
                    .map(|j| (times[j].0.iter().filter(|t| times[i].0.contains(t)).count(), j))
                    .collect();
                rng.shuffle(&mut others);
                others.sort_by(|a, b| b.0.cmp(&a.0));
                let mut opts: Vec<usize> = vec![i];
                opts.extend(others.iter().take(3).map(|o| o.1));
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|&j| j == i).unwrap_or(0);
                let (th, pron, tones) = say(i);
                let (_, ko, note) = times[i];
                let reverse = k >= 8;
                out.push(if reverse {
                    Exercise {
                        badge: "시간 듣기",
                        title: "태국어로 어떻게 말할까요?".into(),
                        prompt_thai: None,
                        prompt_ko: Some(ko.to_string()),
                        speak: None,
                        listen_only: false,
                        body: Body::Choice { options: opts.iter().map(|&j| { let (a, b, c) = say(j); Card::thai(&a, &b, &c) }).collect(), correct },
                        solution: format!("{} = {} ({}) · {}", ko, th, pron, note),
                        solution_speak: Some(th.clone()),
                        words: vec![],
                        sentence: None,
                    }
                } else {
                    Exercise {
                        badge: "시간 듣기",
                        title: if ctx.tts { "몇 시라고 했을까요?".into() } else { "몇 시일까요?".into() },
                        prompt_thai: if ctx.tts { None } else { Some(Prompt { th: th.clone(), pron: pron.clone(), tones: tones.clone() }) },
                        prompt_ko: None,
                        speak: Some(th.clone()),
                        listen_only: ctx.tts,
                        body: Body::Choice { options: opts.iter().map(|&j| Card::ko(times[j].1)).collect(), correct },
                        solution: format!("{} {} = {} · {}", th, pron, ko, note),
                        solution_speak: None,
                        words: vec![],
                        sentence: None,
                    }
                });
            }
        }
        LessonKind::Dates => {
            use crate::data::{MONTH_DAYS, PHONES, WEEKDAYS};
            // (spoken, its Korean, Korean wrong choices, note)
            let mut qs: Vec<((String, String, String), String, Vec<String>, &str)> = Vec::new();
            let mut wd: Vec<usize> = (0..WEEKDAYS.len()).collect();
            rng.shuffle(&mut wd);
            for &i in wd.iter().take(4) {
                let mut others: Vec<String> = (0..WEEKDAYS.len()).filter(|&j| j != i).map(|j| WEEKDAYS[j].1.to_string()).collect();
                rng.shuffle(&mut others);
                qs.push((thai_weekday(i), WEEKDAYS[i].1.to_string(), others, "요일은 วัน + 요일 이름"));
            }
            let mut days: Vec<u32> = MONTH_DAYS.to_vec();
            rng.shuffle(&mut days);
            for &d in days.iter().take(3) {
                // nearby dates are the ones to tell apart (12 / 20 / 21)
                let mut others: Vec<u32> = MONTH_DAYS.iter().copied().filter(|&x| x != d).collect();
                others.sort_by_key(|&x| (x as i32 - d as i32).abs().min(((x % 10) as i32 - (d % 10) as i32).abs() * 3 + 1));
                others.truncate(5);
                rng.shuffle(&mut others);
                qs.push((thai_month_day(d), format!("{}일", d), others.into_iter().map(|x| format!("{}일", x)).collect(), "날짜는 วันที่ + 숫자"));
            }
            let mut ph: Vec<&str> = PHONES.to_vec();
            rng.shuffle(&mut ph);
            for &num in ph.iter().take(3) {
                // wrong choices: the same number with one or two digits changed
                let mut others = Vec::new();
                for k in 0..3 {
                    let mut b: Vec<u8> = num.bytes().collect();
                    let pos = 3 + rng.below(7);
                    b[pos] = b'0' + ((b[pos] - b'0' + 1 + rng.below(8) as u8) % 10);
                    if k == 2 {
                        let p2 = 3 + rng.below(7);
                        b.swap(p2, if p2 == 9 { 8 } else { p2 + 1 });
                    }
                    let s = String::from_utf8(b).unwrap_or_default();
                    if s != num && !others.contains(&phone_ko(&s)) {
                        others.push(phone_ko(&s));
                    }
                }
                qs.push((thai_phone(num), phone_ko(num), others, "전화번호는 숫자를 하나씩 읽어요"));
            }
            for ((th, pron, tones), ko, others, note) in qs {
                let mut opts: Vec<String> = vec![ko.clone()];
                for o in others {
                    if !opts.contains(&o) {
                        opts.push(o);
                    }
                    if opts.len() == 4 {
                        break;
                    }
                }
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|o| o == &ko).unwrap_or(0);
                out.push(Exercise {
                    badge: "요일·날짜 듣기",
                    title: if ctx.tts { "뭐라고 했을까요?".into() } else { "무슨 뜻일까요?".into() },
                    prompt_thai: if ctx.tts { None } else { Some(Prompt { th: th.clone(), pron: pron.clone(), tones }) },
                    prompt_ko: None,
                    speak: Some(th.clone()),
                    listen_only: ctx.tts,
                    body: Body::Choice { options: opts.iter().map(|o| Card::ko(o)).collect(), correct },
                    solution: format!("{} {} = {} · {}", th, pron, ko, note),
                    solution_speak: None,
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Confusables => {
            use crate::data::CONFUSABLES;
            let mut all: Vec<(usize, usize)> = CONFUSABLES.iter().enumerate().flat_map(|(g, (_, ws))| (0..ws.len()).map(move |w| (g, w))).collect();
            rng.shuffle(&mut all);
            for &(g, w) in all.iter().take(10) {
                let (title, words) = CONFUSABLES[g];
                let (th, when, example) = words[w];
                // the group's words, plus one from another group when the group has only two
                let mut opts: Vec<&str> = words.iter().map(|x| x.0).collect();
                if opts.len() < 3 {
                    let og = (g + 1 + rng.below(CONFUSABLES.len() - 1)) % CONFUSABLES.len();
                    let other = CONFUSABLES[og].1;
                    opts.push(other[rng.below(other.len())].0);
                }
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|o| *o == th).unwrap_or(0);
                let (_, pron, _) = spoken(&[th]);
                out.push(Exercise {
                    badge: "헷갈리는 말",
                    title: format!("{} · 이럴 때 쓰는 말은?", title),
                    prompt_thai: None,
                    prompt_ko: Some(when.to_string()),
                    speak: None,
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|o| { let (a, b, c) = spoken(&[o]); Card::thai(&a, &b, &c) }).collect(), correct },
                    solution: format!("{} {} · {} · 예: {}", th, pron, when, example),
                    solution_speak: Some(th.to_string()),
                    words: vec![],
                    sentence: None,
                });
            }
        }
        LessonKind::Placement => {
            let levels = crate::data::LEVELS;
            for (b, lv) in levels.iter().enumerate() {
                let end = levels.get(b + 1).map(|l| l.0).unwrap_or(UNITS.len());
                let units: Vec<usize> = (lv.0..end).collect();
                for q in 0..4 {
                    let u = units[rng.below(units.len())];
                    let unit = &UNITS[u];
                    // two word questions, then two sentence questions per level
                    let (th, pron, right, others): (String, String, String, Vec<String>) = if q < 2 {
                        let i = rng.below(unit.words.len());
                        let w = &unit.words[i];
                        let o = units.iter().flat_map(|&x| UNITS[x].words.iter().map(|w| w.ko.to_string())).collect();
                        (w.th.to_string(), w.pron.to_string(), w.ko.to_string(), o)
                    } else {
                        let i = rng.below(unit.sentences.len());
                        let st = &unit.sentences[i];
                        let o = units.iter().flat_map(|&x| UNITS[x].sentences.iter().map(|s| s.korean())).collect();
                        (sentence_thai(st, ctx.female), sentence_pron(st, ctx.female), st.korean(), o)
                    };
                    let mut wrong: Vec<String> = others.into_iter().filter(|o| o != &right).collect();
                    rng.shuffle(&mut wrong);
                    wrong.dedup();
                    let mut opts = vec![right.clone()];
                    for o in wrong {
                        if !opts.contains(&o) {
                            opts.push(o);
                        }
                        if opts.len() == 4 {
                            break;
                        }
                    }
                    rng.shuffle(&mut opts);
                    let correct = opts.iter().position(|o| o == &right).unwrap_or(0);
                    out.push(Exercise {
                        badge: "실력 테스트",
                        title: format!("{}/12 · 무슨 뜻일까요? 모르면 건너뛰기", b * 4 + q + 1),
                        prompt_thai: Some(Prompt { th: th.clone(), pron, tones: String::new() }),
                        prompt_ko: None,
                        speak: Some(th.clone()),
                        listen_only: false,
                        body: Body::Choice { options: opts.iter().map(|o| Card::ko(o)).collect(), correct },
                        solution: format!("{} = {}", th, right),
                        solution_speak: None,
                        words: vec![],
                        sentence: None,
                    });
                }
            }
        }
        LessonKind::Scene { n } => out.extend(scene_exercises(n, rng, ctx)),
        LessonKind::Dialogue => {
            let mut open = crate::data::dialogues_open(ctx.done);
            rng.shuffle(&mut open);
            let replies: Vec<(String, String, String)> = crate::data::DIALOGUES
                .iter()
                .map(|&(_, _, ru, ri)| {
                    let s = &UNITS[ru].sentences[ri];
                    (sentence_thai(s, ctx.female), sentence_pron(s, ctx.female), sentence_tones(s, ctx.female))
                })
                .collect();
            for &k in open.iter().take(8) {
                let (au, ai, ru, ri) = crate::data::DIALOGUES[k];
                let (a, r) = (&UNITS[au].sentences[ai], &UNITS[ru].sentences[ri]);
                let right = replies[k].clone();
                let mut wrong: Vec<(String, String, String)> = Vec::new();
                let mut order: Vec<usize> = (0..replies.len()).collect();
                rng.shuffle(&mut order);
                for j in order {
                    if replies[j].0 != right.0 && !wrong.iter().any(|w| w.0 == replies[j].0) {
                        wrong.push(replies[j].clone());
                    }
                    if wrong.len() == 3 {
                        break;
                    }
                }
                let mut opts = vec![right.clone()];
                opts.extend(wrong);
                rng.shuffle(&mut opts);
                let correct = opts.iter().position(|o| o.0 == right.0).unwrap_or(0);
                out.push(Exercise {
                    badge: "대화",
                    title: "상대가 이렇게 말했어요. 알맞은 대답은?".into(),
                    prompt_thai: Some(Prompt { th: sentence_thai(a, ctx.female), pron: sentence_pron(a, ctx.female), tones: sentence_tones(a, ctx.female) }),
                    prompt_ko: Some(a.korean()),
                    speak: Some(sentence_thai(a, ctx.female)),
                    listen_only: false,
                    body: Body::Choice { options: opts.iter().map(|o| Card::thai(&o.0, &o.1, &o.2)).collect(), correct },
                    solution: format!("{} · {} = {}", right.0, right.1, r.korean()),
                    solution_speak: Some(right.0.clone()),
                    words: vec![],
                    sentence: Some((ru, ri)),
                });
            }
        }
        LessonKind::Mistakes => {
            let cycle = [Kind::Thai, Kind::Meaning, Kind::Listen, Kind::Tone];
            let (mut wc, mut sc) = (0usize, 0usize);
            for &(u, item, is_sentence) in ctx.mistakes.iter().take(12) {
                if is_sentence {
                    let s = &UNITS[u].sentences[item];
                    let k = match sc % 3 {
                        1 if s.ko.len() >= 2 => Kind::ToKorean,
                        2 => Kind::Dictation,
                        _ => Kind::Build,
                    };
                    sc += 1;
                    out.push(make(rng, k, u, 0, item, &[], ctx));
                } else {
                    let k = cycle[wc % cycle.len()];
                    wc += 1;
                    out.push(make(rng, k, u, item, 0, &[], ctx));
                }
            }
            rng.shuffle(&mut out);
        }
        LessonKind::Practice => {
            let focus: Vec<(usize, usize)> = if ctx.focus.is_empty() { (0..5).map(|i| (0, i)).collect() } else { ctx.focus.to_vec() };
            let take = focus.len().min(7);
            let cycle = [Kind::Meaning, Kind::Listen, Kind::Thai, Kind::Tone, Kind::Meaning, Kind::Thai, Kind::Listen];
            for (k, &(u, i)) in focus.iter().take(take).enumerate() {
                let mut kind = cycle[k % cycle.len()];
                if kind == Kind::Tone && UNITS[u].words[i].tone.chars().count() != 1 {
                    kind = Kind::Thai;
                }
                out.push(make(rng, kind, u, i, 0, &focus, ctx));
            }
            // Matching with the weakest words.
            let (u0, i0) = focus[0];
            let weakest: Vec<(usize, usize)> = focus.iter().copied().take(5).collect();
            out.push(make(rng, Kind::Match, u0, i0, 0, &weakest, ctx));
            // Sentences that are due come back on their own schedule (up to three);
            // otherwise one sentence using a weak word.
            let n_sent = ctx.sentences.len().min(3);
            for (k, &(su, si)) in ctx.sentences.iter().take(3).enumerate() {
                let s = &UNITS[su].sentences[si];
                let kind = match k % 3 {
                    1 if s.ko.len() >= 2 => Kind::ToKorean,
                    2 => Kind::Dictation,
                    _ => Kind::Build,
                };
                out.push(make(rng, kind, su, 0, si, &[], ctx));
            }
            if n_sent == 0 {
                let unit = &UNITS[u0];
                let w0 = unit.words[i0].th;
                let sent = unit.sentences.iter().position(|s| sentence_tokens(s, ctx.female).contains(&w0)).unwrap_or_else(|| rng.below(unit.sentences.len()));
                out.push(make(rng, Kind::Build, u0, i0, sent, &focus, ctx));
            }
            // Mix the order a little but keep matching and the sentences near the end.
            let n = out.len();
            let tail = 1 + n_sent.max(1);
            rng.shuffle(&mut out[..n - tail]);
        }
    }
    out
}

/// The turns of a conversation scene as exercises (also played at the end of a unit's review lesson).
fn scene_exercises(n: usize, rng: &mut Rng, ctx: &Ctx) -> Vec<Exercise> {
    let mut out = Vec::new();
        use crate::data::{Cue, SCENES};
        let scene = &SCENES[n.min(SCENES.len() - 1)];
        let line = |(u, i): (usize, usize)| {
            let s = &UNITS[u].sentences[i];
            (sentence_thai(s, ctx.female), sentence_pron(s, ctx.female), sentence_tones(s, ctx.female))
        };
        let total = scene.turns.len();
        for (k, (cue, ans)) in scene.turns.iter().enumerate() {
            let right = line(*ans);
            // wrong choices: other lines of this scene first (right words, wrong moment), then the same unit
            let mut wrong: Vec<(String, String, String)> = Vec::new();
            let mut pool: Vec<(usize, usize)> = scene.turns.iter().map(|t| t.1).filter(|a| a != ans).collect();
            rng.shuffle(&mut pool);
            let mut more: Vec<(usize, usize)> = (0..UNITS[ans.0].sentences.len()).map(|i| (ans.0, i)).filter(|a| a != ans).collect();
            rng.shuffle(&mut more);
            for a in pool.into_iter().take(2).chain(more) {
                let l = line(a);
                if l.0 != right.0 && !wrong.iter().any(|w| w.0 == l.0) {
                    wrong.push(l);
                }
                if wrong.len() == 3 {
                    break;
                }
            }
            let mut opts = vec![right.clone()];
            opts.extend(wrong);
            rng.shuffle(&mut opts);
            let correct = opts.iter().position(|o| o.0 == right.0).unwrap_or(0);
            let (title, prompt_thai, speak) = match cue {
                Cue::Say(text) => (format!("{}/{} · {}", k + 1, total, text), None, None),
                Cue::Hear(u, i) => {
                    let (th, pron, tones) = line((*u, *i));
                    (format!("{}/{} · 상대의 말에 뭐라고 할까요?", k + 1, total), Some(Prompt { th: th.clone(), pron, tones }), Some(th))
                }
            };
            let r = &UNITS[ans.0].sentences[ans.1];
            out.push(Exercise {
                badge: "대화 장면",
                title,
                prompt_thai,
                prompt_ko: None,
                speak,
                listen_only: false,
                body: Body::Choice { options: opts.iter().map(|o| Card::thai(&o.0, &o.1, &o.2)).collect(), correct },
                solution: format!("{} · {} = {}", right.0, right.1, r.korean()),
                solution_speak: Some(right.0.clone()),
                words: vec![],
                sentence: Some(*ans),
            });
        }
    out
}

/// A price in Thai words: (Thai, Hangul pronunciation, tone arrows), e.g. 350 → สามร้อยห้าสิบบาท.
/// Up to 99,999. A leading หนึ่ง before ร้อย/พัน/หมื่น is left out (ร้อยห้าสิบ), a final 1 after
/// tens is เอ็ด (สิบเอ็ด), 2 tens is ยี่สิบ.
pub fn thai_price(n: u32) -> (String, String, String) {
    let mut parts = number_words(n);
    parts.push("บาท");
    spoken(&parts)
}

const DIGIT: [&str; 10] = ["ศูนย์", "หนึ่ง", "สอง", "สาม", "สี่", "ห้า", "หก", "เจ็ด", "แปด", "เก้า"];

/// (Thai, Hangul pronunciation, tone arrows) of a phrase made of known words.
fn spoken(parts: &[&str]) -> (String, String, String) {
    let th: String = parts.concat();
    let pron: Vec<&str> = parts.iter().map(|p| token_info(p).0).collect();
    let tones: String = parts.iter().map(|p| tone_marks(token_info(p).1)).collect::<Vec<_>>().join(" ");
    (th, pron.join(" "), tones)
}

/// The words of a number up to 99,999 (see thai_price).
fn number_words(n: u32) -> Vec<&'static str> {
    let mut parts: Vec<&'static str> = Vec::new();
    let places = [(10_000, "หมื่น"), (1000, "พัน"), (100, "ร้อย")];
    let mut rest = n;
    for (value, word) in places {
        let d = (rest / value) as usize;
        rest %= value;
        if d > 0 {
            if !(d == 1 && parts.is_empty()) {
                parts.push(DIGIT[d]);
            }
            parts.push(word);
        }
    }
    let tens = (rest / 10) as usize;
    let ones = (rest % 10) as usize;
    match tens {
        0 => {}
        1 => parts.push("สิบ"),
        2 => parts.extend(["ยี่", "สิบ"]),
        d => parts.extend([DIGIT[d], "สิบ"]),
    }
    if ones == 1 && n > 10 {
        parts.push("เอ็ด");
    } else if ones > 0 || n == 0 {
        parts.push(DIGIT[ones]);
    }
    parts
}

/// A weekday: วัน + day name, e.g. วันจันทร์.
pub fn thai_weekday(i: usize) -> (String, String, String) {
    spoken(&["วัน", crate::data::WEEKDAYS[i].0])
}

/// A day of the month: วันที่ + number, e.g. วันที่สิบห้า (the 15th).
pub fn thai_month_day(d: u32) -> (String, String, String) {
    let mut parts = vec!["วัน", "ที่"];
    parts.extend(number_words(d));
    spoken(&parts)
}

/// A phone number read digit by digit in three groups (081 234 5678); the Thai text keeps the
/// spaces so the voice pauses between groups.
pub fn thai_phone(num: &str) -> (String, String, String) {
    let groups = [&num[..3], &num[3..6], &num[6..]];
    let mut th = Vec::new();
    let mut pron = Vec::new();
    let mut tones = Vec::new();
    for g in groups {
        let parts: Vec<&str> = g.bytes().map(|b| DIGIT[(b - b'0') as usize]).collect();
        let (t, p, n) = spoken(&parts);
        th.push(t);
        pron.push(p);
        tones.push(n);
    }
    (th.join(" "), pron.join(" · "), tones.join("  "))
}

/// "081-234-5678"
fn phone_ko(num: &str) -> String {
    format!("{}-{}-{}", &num[..3], &num[3..6], &num[6..])
}

/// "1,500바트"
fn baht_ko(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out}바트")
}

/// Review export of what the drills and conversations say (`--dump-extra`): one tab-separated
/// line per item: sheet, group, number, Thai (male), Thai (female), Hangul, tones, Korean, note.
pub fn dump_extra() -> String {
    use crate::data::{Cue, DIALOGUES, MONTH_DAYS, PHONES, PRICES, SCENES, TIMES, WEEKDAYS};
    let mut out = String::new();
    let mut line = |cols: [&str; 9]| {
        out.push_str(&cols.join("\t"));
        out.push('\n');
    };
    for (k, &n) in PRICES.iter().enumerate() {
        let (th, pr, tn) = thai_price(n);
        line(["숫자·시간", "가격", &(k + 1).to_string(), &th, "", &pr, &tn, &baht_ko(n), ""]);
    }
    for (k, (toks, ko, note)) in TIMES.iter().enumerate() {
        let (th, pr, tn) = spoken(toks);
        line(["숫자·시간", "시간", &(k + 1).to_string(), &th, "", &pr, &tn, ko, note]);
    }
    for k in 0..WEEKDAYS.len() {
        let (th, pr, tn) = thai_weekday(k);
        line(["숫자·시간", "요일", &(k + 1).to_string(), &th, "", &pr, &tn, WEEKDAYS[k].1, ""]);
    }
    for (k, &d) in MONTH_DAYS.iter().enumerate() {
        let (th, pr, tn) = thai_month_day(d);
        line(["숫자·시간", "날짜", &(k + 1).to_string(), &th, "", &pr, &tn, &format!("{d}일"), ""]);
    }
    for (k, num) in PHONES.iter().enumerate() {
        let (th, pr, tn) = thai_phone(num);
        line(["숫자·시간", "전화번호(숫자 하나씩)", &(k + 1).to_string(), &th, "", &pr, &tn, &phone_ko(num), "가짜 번호"]);
    }
    let sent = |u: usize, i: usize| {
        let s = &UNITS[u].sentences[i];
        (sentence_thai(s, false), sentence_thai(s, true), sentence_pron(s, false), s.korean(), format!("단원 {} 문장 {}", u + 1, i + 1))
    };
    for sc in SCENES {
        let group = match sc.unit {
            Some(u) => format!("단원 {} · {}", u + 1, sc.title),
            None => format!("상황 · {}", sc.title),
        };
        for (t, (cue, (u, i))) in sc.turns.iter().enumerate() {
            let situation = match cue {
                Cue::Say(ko) => format!("(상황) {ko}"),
                Cue::Hear(hu, hi) => {
                    let (m, _, _, ko, _) = sent(*hu, *hi);
                    format!("(상대가 하는 말) {m} · {ko}")
                }
            };
            let (m, f, pr, ko, src) = sent(*u, *i);
            let f = if f == m { String::new() } else { f };
            line(["대화 장면", &group, &(t + 1).to_string(), &m, &f, &pr, &situation, &ko, &src]);
        }
    }
    for (k, &(au, ai, ru, ri)) in DIALOGUES.iter().enumerate() {
        let (am, _, _, ako, _) = sent(au, ai);
        let (m, f, pr, ko, src) = sent(ru, ri);
        let f = if f == m { String::new() } else { f };
        line(["대화 장면", "짧은 대화(묻고 답하기)", &(k + 1).to_string(), &m, &f, &pr, &format!("(묻는 말) {am} · {ako}"), &ko, &src]);
    }
    for (u, unit) in UNITS.iter().enumerate() {
        for (k, tip) in crate::tips::of(u).iter().enumerate() {
            line(["단원 요점", &format!("단원 {} · {}", u + 1, unit.title), &(k + 1).to_string(), "", "", "", "", tip, ""]);
        }
    }
    for (title, words) in crate::data::CONFUSABLES {
        for (k, (th, when, ex)) in words.iter().enumerate() {
            line(["헷갈리는 말", title, &(k + 1).to_string(), th, "", "", ex, when, ""]);
        }
    }
    out
}

/// Checks that every lesson can be answered. Used by `--selftest`.
pub fn selftest(check_audio: bool) -> Result<String, String> {
    for (title, words) in crate::data::CONFUSABLES {
        for (th, _, _) in *words {
            if token_info(th).0.is_empty() {
                return Err(format!("confusable word {th} ({title}) is not a course word"));
            }
        }
    }
    if crate::tips::TIPS.len() != UNITS.len() {
        return Err(format!("unit tips: {} for {} units", crate::tips::TIPS.len(), UNITS.len()));
    }
    let mut n = 0;
    for (u, unit) in UNITS.iter().enumerate() {
        for w in unit.words {
            if w.tone.is_empty() {
                return Err(format!("no tone for {}", w.th));
            }
        }
        for s in unit.sentences {
            for female in [false, true] {
                for t in sentence_tokens(s, female) {
                    if token_info(t).0.is_empty() {
                        return Err(format!("no pronunciation for {t}"));
                    }
                }
            }
        }
        for lesson in 0..crate::data::LESSONS_PER_UNIT {
            for female in [false, true] {
                for tts in [false, true] {
                    for seed in 1..30u64 {
                        let mut rng = Rng::new(seed);
                        let ctx = Ctx { tts, female, focus: &[], mistakes: &[], done: &[9; 64], sentences: &[] };
                        for ex in build(LessonKind::Normal { unit: u, lesson }, &mut rng, &ctx) {
                            check_ex(&ex, female)?;
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    // practice
    let focus: Vec<(usize, usize)> = vec![(2, 3), (0, 6), (4, 1), (5, 9), (1, 0), (3, 2)];
    for seed in 1..50u64 {
        let mut rng = Rng::new(seed);
        let due_s: Vec<(usize, usize)> = vec![(0, 1), (7, 2), (20, 0), (3, 4)];
        for ex in build(LessonKind::Practice, &mut rng, &Ctx { tts: seed % 3 != 0, female: seed % 2 == 0, focus: &focus, mistakes: &[], done: &[9; 64], sentences: if seed % 2 == 0 { &due_s } else { &[] } }) {
            check_ex(&ex, seed % 2 == 0)?;
            n += 1;
        }
        for kind in [LessonKind::Letters, LessonKind::Vowels, LessonKind::Spelling, LessonKind::ConsonantClass, LessonKind::ToneRules, LessonKind::Finals, LessonKind::Reading, LessonKind::SentenceReading, LessonKind::Signs, LessonKind::Digits, LessonKind::ToneEar, LessonKind::Prices, LessonKind::Times, LessonKind::Dates, LessonKind::Confusables, LessonKind::Dialogue, LessonKind::Placement] {
            for focus_set in [&[][..], &focus[..]] {
                let es = build(kind, &mut rng, &Ctx { tts: true, female: false, focus: focus_set, mistakes: &[], done: &[9; 64], sentences: &[] });
                if es.len() < 8 {
                    return Err(format!("{kind:?} lesson too short: {}", es.len()));
                }
                for e in es {
                    check_ex(&e, false)?;
                    n += 1;
                }
            }
        }
        for sn in 0..crate::data::SCENES.len() {
            let es = build(LessonKind::Scene { n: sn }, &mut rng, &Ctx { tts: true, female: seed % 2 == 0, focus: &[], mistakes: &[], done: &[9; 64], sentences: &[] });
            if es.len() != crate::data::SCENES[sn].turns.len() {
                return Err(format!("scene {sn} lost turns"));
            }
            for e in es {
                if let Body::Choice { options, .. } = &e.body {
                    if options.len() < 3 {
                        return Err(format!("scene {sn}: too few choices"));
                    }
                }
                check_ex(&e, seed % 2 == 0)?;
                n += 1;
            }
        }
        let mistakes: Vec<(usize, usize, bool)> = vec![(0, 2, false), (3, 1, true), (6, 4, true), (11, 9, false), (9, 3, true), (1, 0, false)];
        let ex = build(LessonKind::Mistakes, &mut rng, &Ctx { tts: seed % 3 == 0, female: seed % 2 == 0, focus: &[], mistakes: &mistakes, done: &[9; 64], sentences: &[] });
        if ex.len() != mistakes.len() {
            return Err("mistake review lost questions".into());
        }
        for e in ex {
            check_ex(&e, seed % 2 == 0)?;
            n += 1;
        }
    }
    let mut missing = 0usize;
    let mut first_missing = String::new();
    for t in all_speech() {
        if !crate::audio::clip_decodes(&t) {
            missing += 1;
            if first_missing.is_empty() {
                first_missing = t;
            }
        }
    }
    if check_audio && missing > 0 {
        return Err(format!("no playable recording for {missing} phrases, e.g. {first_missing} (run tools/make_audio_google.py)"));
    }
    Ok(format!("{n} exercises checked, {} recordings present, {missing} missing", all_speech().len() - missing))
}

fn check_ex(ex: &Exercise, female: bool) -> Result<(), String> {
    match &ex.body {
        Body::Choice { options, correct } => {
            if *correct >= options.len() || options.len() < 2 {
                return Err(format!("bad choice in {}", ex.title));
            }
        }
        Body::Tiles { tiles, accepted, .. } => {
            let main = &accepted[0];
            let mut have: Vec<&str> = tiles.iter().map(|t| t.main.as_str()).collect();
            for t in main {
                match have.iter().position(|h| h == t) {
                    Some(p) => {
                        have.remove(p);
                    }
                    None => return Err(format!("tile {t} missing in {}", ex.solution)),
                }
            }
            for t in other_form(female) {
                if tiles.iter().any(|c| c.main == t) {
                    return Err(format!("other speech form {t} offered in {}", ex.solution));
                }
            }
        }
        Body::Flash { th, ko, .. } => {
            if th.is_empty() || ko.is_empty() {
                return Err("empty card".into());
            }
        }
        Body::Match { left, right, right_to_left } => {
            if left.len() != right.len() || right_to_left.len() != right.len() || left.len() != ex.words.len() {
                return Err("bad match".into());
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- speech list

/// Stable id of a spoken text (FNV-1a, 64 bit). Used to find its recording in the voice pack.
pub fn speech_id(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Every Thai text the app can read aloud (both speech forms), without duplicates.
pub fn all_speech() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: String| {
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    };
    for unit in UNITS {
        for w in unit.words {
            add(w.th.to_string());
        }
        for s in unit.sentences {
            for female in [false, true] {
                add(sentence_thai(s, female));
                for t in sentence_tokens(s, female) {
                    add(t.to_string());
                }
            }
        }
    }
    for (t, _, _) in EXTRA_TOKENS {
        add(t.to_string());
    }
    for &n in crate::data::PRICES {
        add(thai_price(n).0);
    }
    for (toks, _, _) in crate::data::TIMES {
        add(toks.concat());
    }
    for i in 0..crate::data::WEEKDAYS.len() {
        add(thai_weekday(i).0);
    }
    for &d in crate::data::MONTH_DAYS {
        add(thai_month_day(d).0);
    }
    for num in crate::data::PHONES {
        add(thai_phone(num).0);
    }
    for c in crate::data::all_consonants() {
        add(c.name.to_string());
    }
    for r in crate::data::TONE_RULES {
        add(r.example.to_string());
    }
    for d in crate::data::DIGITS {
        add(d.name.to_string());
    }
    for sg in crate::data::SIGNS {
        add(sg.th.to_string());
    }
    for sp in crate::data::SPECIALS {
        for (th, _, _) in sp.examples {
            add(th.to_string());
        }
    }
    for f in crate::data::FINALS {
        add(f.example.to_string());
    }
    for v in crate::data::VOWELS {
        add(v.example.to_string());
    }
    for t in TONES {
        add(t.example.to_string());
    }
    out
}

/// All course content as tab-separated lines, for the native-speaker review sheet
/// (`sawasdee --dump-content`, see tools/export_review_sheet.py).
/// Columns: kind, unit, number, Thai (male form), Thai (female form), Hangul pronunciation, tones, Korean meaning, note.
pub fn dump_content() -> String {
    use crate::data::{class_name, CONSONANTS, CONSONANTS_MORE, FINALS, TONES, TONE_RULES, VOWELS};
    let mut out = String::new();
    let mut line = |cols: [&str; 9]| {
        out.push_str(&cols.join("\t"));
        out.push('\n');
    };
    for (u, unit) in UNITS.iter().enumerate() {
        let unit_name = format!("{}. {}", u + 1, unit.title);
        for (i, w) in unit.words.iter().enumerate() {
            line(["단어", &unit_name, &(i + 1).to_string(), w.th, "", w.pron, &format!("{} {}", w.tone, tone_marks(w.tone)), w.ko, ""]);
        }
        for (i, s) in unit.sentences.iter().enumerate() {
            let tones = sentence_tones(s, false);
            line(["문장", &unit_name, &(i + 1).to_string(), &sentence_thai(s, false), &sentence_thai(s, true), &sentence_pron(s, false), &tones, &s.korean(), ""]);
        }
    }
    for (th, pron, tone) in EXTRA_TOKENS {
        line(["보조 단어", "문장에만 나옴", "", th, "", pron, &format!("{} {}", tone, tone_marks(tone)), "", ""]);
    }
    for c in CONSONANTS.iter().chain(CONSONANTS_MORE.iter()) {
        line(["자음", "알파벳", c.letter, c.name, "", c.name_pron, class_name(c.class), &format!("{} · {}", c.sound, c.meaning), ""]);
    }
    for v in VOWELS {
        line(["모음", "알파벳", v.form, v.example, "", v.example_pron, "", v.sound, ""]);
    }
    for f in FINALS {
        line(["받침", "알파벳", f.sound, f.example, "", f.example_pron, "", &format!("글자: {} · {}", f.letters, f.example_ko), ""]);
    }
    for t in TONES {
        line(["성조", "알파벳", &t.code.to_string(), t.example, "", t.example_pron, t.mark, &format!("{} · {} · {}", t.name, t.how, t.example_ko), ""]);
    }
    for d in crate::data::DIGITS {
        line(["숫자", "알파벳", d.glyph, d.name, "", d.pron, "", d.ko, ""]);
    }
    for sg in crate::data::SIGNS {
        line(["표지판", "알파벳", "", sg.th, "", sg.pron, "", sg.ko, ""]);
    }
    for sp in crate::data::SPECIALS {
        for (th, pr, ko) in sp.examples {
            line(["특수 표기", sp.title, "", th, "", pr, "", ko, ""]);
        }
    }
    for r in TONE_RULES {
        line(["성조 규칙", "알파벳", class_name(r.class), r.example, "", r.example_pron, &r.tone.to_string(), &format!("{} · {}", r.when, r.example_ko), ""]);
    }
    out
}
