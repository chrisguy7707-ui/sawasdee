//! Screen frame: phone bars, the cover, the desktop menu and side panel, "오늘 할 일".

use super::*;

impl App {
    /// Phone layout: a slim top bar with the stats and a tab bar at the bottom.
    pub(super) fn mobile_bars(&mut self, ui: &mut Ui) {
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
    pub(super) fn mobile_cards(&mut self, ui: &mut Ui, now: f64, w: f32) {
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
    pub(super) fn todo_row(ui: &mut Ui, done: bool, title: &str, sub: &str, line_above: bool) -> bool {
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
    pub(super) fn splash_screen(&mut self, ui: &mut Ui, now: f64) {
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

    pub(super) fn main_screen(&mut self, ui: &mut Ui, now: f64) {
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

    pub(super) fn nav(&mut self, ui: &mut Ui) {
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

    pub(super) fn sound_row(&mut self, ui: &mut Ui) {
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

    pub(super) fn stat_row(&mut self, ui: &mut Ui) {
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

    pub(super) fn side(&mut self, ui: &mut Ui, now: f64) {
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
