//! The 단어장 tab: words, phrasebook, confusable words.

use super::*;

impl App {
    // ------------------------------------------------------------ words tab

    pub(super) fn words_tab(&mut self, ui: &mut Ui, now: f64) {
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
    pub(super) fn chip(ui: &mut Ui, label: &str, on: bool) -> bool {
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
    pub(super) fn scene_chip(ui: &mut Ui, label: &str, locked: bool) -> bool {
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

    pub(super) fn word_list(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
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
    pub(super) fn word_row(&mut self, ui: &mut Ui, col_w: f32, u: usize, i: usize, line: bool, show_unit: bool) {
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
    pub(super) fn confusables(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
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
    pub(super) fn phrasebook(&mut self, ui: &mut Ui, col_w: f32) {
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
}
