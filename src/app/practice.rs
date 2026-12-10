//! The 연습 tab: reviews, listening drills, conversations, the mistake notebook.

use super::*;

impl App {
    // ------------------------------------------------------------ mistake notebook tab

    pub(super) fn practice_tab(&mut self, ui: &mut Ui, now: f64) {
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
    pub(super) fn practice_row(ui: &mut Ui, title: &str, sub: &str, first: bool) -> bool {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(10), hover());
        }
        if !first {
            p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, border()));
        }
        // keep both lines clear of the arrow on narrow screens (or with the phone's large text setting)
        let text_w = w - 30.0;
        let g = fit_text(p, title, 16.0, 13.0, fg(), text_w);
        p.galley(Pos2::new(rect.left() + 4.0, rect.top() + 19.0 - g.size().y / 2.0), g, fg());
        let g = fit_plain(p, sub, 13.0, 10.0, muted(), text_w);
        p.galley(Pos2::new(rect.left() + 4.0, rect.top() + 40.0 - g.size().y / 2.0), g, muted());
        let (cx, cy) = (rect.right() - 12.0, rect.center().y);
        p.line_segment([Pos2::new(cx - 4.0, cy - 6.0), Pos2::new(cx + 2.0, cy)], Stroke::new(2.0, faint()));
        p.line_segment([Pos2::new(cx + 2.0, cy), Pos2::new(cx - 4.0, cy + 6.0)], Stroke::new(2.0, faint()));
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// The practice hub: review, listening drills, conversations, confusable words.
    pub(super) fn practice_hub(&mut self, ui: &mut Ui, col_w: f32) -> Option<LessonKind> {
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
                items.push((LessonKind::Mistakes, "틀린 문제 다시 풀기", format!("오답 노트 {}개 · 목록은 맨 아래", n)));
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
}
