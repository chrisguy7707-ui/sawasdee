//! A lesson in progress: exercises, checking answers, the summary.

use super::*;

impl App {
    pub(super) fn lesson_screen(&mut self, ui: &mut Ui, now: f64) {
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

    pub(super) fn check(&mut self, run: &mut Run, skipped: bool) {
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

    pub(super) fn exercise_ui(&mut self, ui: &mut Ui, run: &mut Run, now: f64, digit: Option<usize>, backspace: bool) {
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
                    let bw = ui.available_width().clamp(96.0, 140.0);
                    let r = outline_button(ui, "천천히 듣기", vec2(bw, 44.0), PRIMARY);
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

    pub(super) fn summary_screen(&mut self, ui: &mut Ui, now: f64) {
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
