//! First run: choosing speech style and level.

use super::*;

impl App {
    pub(super) fn choice_box(ui: &mut Ui, size: Vec2, selected: bool, title: &str, line1: &str, line2: &str, accent: Color32) -> bool {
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

    pub(super) fn welcome_screen(&mut self, ui: &mut Ui) {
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
