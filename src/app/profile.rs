//! The 내 정보 tab, plus recording, backup, widget and reminder helpers.

use super::*;

impl App {
    /// Profile "정보" sections: learning summary, notice about AI voice and checking, licenses.
    /// Reads the learner's recording and the native clip and works out their pitch shapes.
    pub(super) fn analyze_voice(&mut self, text: &str) {
        self.rec_mine = notify::rec_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| crate::pitch::parse_wav(&b))
            .map(|pcm| crate::pitch::shape(&pcm, 60))
            .unwrap_or_default();
        self.rec_native = crate::audio::clip_pcm(text).map(|pcm| crate::pitch::shape(&pcm, 60)).unwrap_or_default();
    }

    /// The learner stopped (or the time ran out): keep the recording if there is one and analyse it.
    pub(super) fn finish_recording(&mut self, text: &str) {
        notify::rec_stop();
        if notify::rec_has() {
            self.rec = RecUi::Have;
            self.analyze_voice(text);
        } else {
            self.rec = RecUi::Idle;
        }
    }

    /// The backup text: a header line and the whole learning record.
    pub(super) fn backup_code(&self) -> String {
        format!("{}\n{}", BACKUP_HEADER, ron::to_string(&self.p).unwrap_or_default())
    }

    pub(super) fn parse_backup(text: &str) -> Result<Progress, String> {
        let text = text.trim();
        let body = text.strip_prefix(BACKUP_HEADER).ok_or("사왓디 백업 코드가 아니에요. 코드를 다시 복사해 주세요")?;
        ron::from_str::<Progress>(body.trim()).map_err(|_| "백업 코드가 깨졌어요. 처음부터 끝까지 복사했는지 확인해 주세요".to_string())
    }

    /// Books (or cancels) the daily reminders to match the saved settings.
    /// Android home-screen widget: today's review count and the streak.
    pub(super) fn push_widget(&self) {
        if self.demo || self.shot.is_some() {
            return;
        }
        let due = (self.p.due_count() + self.p.due_sentences().len()) as u32;
        notify::widget_update(due, self.p.streak_now(), self.p.last_day == today());
    }

    /// The reminder messages, with the learner's own numbers where they help
    /// (one message is shown per day, in turn).
    pub(super) fn reminder_messages(&self) -> Vec<String> {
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

    pub(super) fn sync_reminder(&self) {
        if self.p.reminder_on {
            notify::schedule_messages(self.p.reminder_min, &self.reminder_messages(), self.p.last_day == today());
        } else {
            notify::cancel();
        }
    }

    pub(super) fn about_sections(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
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
            ui.label(RichText::new(include_str!("../../assets/legal/licenses.txt")).font(font(12.0)).color(muted()));
        });
    }

    // ------------------------------------------------------------ profile tab

    pub(super) fn profile_tab(&mut self, ui: &mut Ui, now: f64) {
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
                                let tight = cw < 140.0;
                                let (ic_x, tx, is) = if tight { (24.0, 46.0, 0.8) } else { (34.0, 64.0, 1.0) };
                                let ic = Pos2::new(r.left() + ic_x, r.center().y);
                                match icon {
                                    0 => paint_flame(p, ic, 30.0 * is, *c),
                                    1 => paint_bolt(p, ic, 30.0 * is, *c),
                                    2 => paint_check(p, ic, 26.0 * is, *c, 6.0 * is),
                                    _ => {
                                        p.text(ic, Align2::CENTER_CENTER, "ก", bold(28.0 * is), *c);
                                    }
                                }
                                let text_w = r.right() - r.left() - tx - 8.0;
                                let g = fit_text(p, value, 20.0, 14.0, fg(), text_w);
                                p.galley(Pos2::new(r.left() + tx, r.center().y - 11.0 - g.size().y / 2.0), g, fg());
                                let g = fit_plain(p, label, 14.0, 10.0, muted(), text_w);
                                p.galley(Pos2::new(r.left() + tx, r.center().y + 14.0 - g.size().y / 2.0), g, muted());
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
    pub(super) fn calendar_card(&self, ui: &mut Ui, col_w: f32) {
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
    pub(super) fn unit_memory_card(&self, ui: &mut Ui, col_w: f32) {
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
    pub(super) fn tone_card_profile(&mut self, ui: &mut Ui, col_w: f32, now: f64) {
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
    pub(super) fn quit_app(&mut self, ctx: &egui::Context) {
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
