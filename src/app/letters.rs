//! The 알파벳 tab: letter tables and letter quizzes.

use super::*;

impl App {
    pub(super) fn page_header(ui: &mut Ui, title: &str, sub: &str) {
        ui.add_space(26.0);
        // the little elephant sits at the right end of the title line
        ui.label(RichText::new(title).font(bold(28.0)));
        ui.label(RichText::new(sub).font(font(15.0)).color(muted()));
        ui.add_space(14.0);
    }

    pub(super) fn letters_tab(&mut self, ui: &mut Ui) {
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

    /// "특수 표기" page: letter clusters, leading ห and อ, silent letters, the repeat sign.
    pub(super) fn specials_page(&mut self, ui: &mut Ui, col_w: f32) {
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
    pub(super) fn digits_page(&mut self, ui: &mut Ui, col_w: f32) {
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
    pub(super) fn finals_page(&mut self, ui: &mut Ui, col_w: f32) {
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
    pub(super) fn tone_rules_page(&mut self, ui: &mut Ui, col_w: f32) {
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
}
