//! The 학습 tab: the lesson path.

use super::*;

impl App {
    pub(super) fn learn_tab(&mut self, ui: &mut Ui, now: f64) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let col_w = 560.0f32.min(full - 48.0);
            let left = ui.max_rect().left() + (full - col_w) / 2.0;
            ui.add_space(24.0);
            let current = self.p.current();
            if full < 760.0 || self.force_narrow {
                ui.add_space(0.0);
                let pad = ((full - col_w) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        self.mobile_cards(ui, now, col_w);
                    });
                });
            }
            let mut start: Option<(usize, usize)> = None;
            let mut locked_click = false;
            for (u, unit) in UNITS.iter().enumerate() {
                let color = rgb(unit.color);
                // course level heading at the start of each level
                if let Some((name, desc)) = crate::data::level_start(u) {
                    let (row, _) = ui.allocate_exact_size(vec2(full, if u == 0 { 56.0 } else { 80.0 }), Sense::hover());
                    let p = ui.painter();
                    let y = row.bottom() - 30.0;
                    let g = p.layout_no_wrap(format!("{name} 과정 · {desc}"), bold(15.0), muted());
                    let tw = g.size().x + 30.0;
                    let cx = left + col_w / 2.0;
                    p.line_segment([Pos2::new(left, y), Pos2::new(cx - tw / 2.0, y)], Stroke::new(2.0, border()));
                    p.line_segment([Pos2::new(cx + tw / 2.0, y), Pos2::new(left + col_w, y)], Stroke::new(2.0, border()));
                    p.galley(Pos2::new(cx - g.size().x / 2.0, y - g.size().y / 2.0), g, muted());
                }
                // banner
                let (row, _) = ui.allocate_exact_size(vec2(full, 92.0), Sense::hover());
                let banner = Rect::from_min_size(Pos2::new(left, row.top()), vec2(col_w, 88.0));
                // tapping the banner shows the unit's tips
                let banner_tap = ui.interact(banner, ui.scope_id().with(("banner", u)), Sense::click());
                let paid_locked = self.paywall_locks(u);
                let unlocked = !paid_locked && (self.p.done[u] > 0 || current.map(|c| c.0 == u).unwrap_or(false) || u == 0);
                let bc = if unlocked { color } else { faint() };
                let p = ui.painter();
                soft_shadow(p, banner, CornerRadius::same(22), 1.2);
                p.rect_filled(banner, CornerRadius::same(22), bc);
                p.rect_filled(Rect::from_min_max(banner.min, Pos2::new(banner.max.x, banner.min.y + banner.height() * 0.5)), CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 }, Color32::from_white_alpha(14));
                if col_w >= 420.0 {
                    paint_diamond_row(p, banner.left_bottom() + vec2(30.0, -9.0), (col_w / 22.0) as usize - 2, 22.0, 4.5, Color32::from_white_alpha(38));
                }
                p.text(banner.left_top() + vec2(22.0, if col_w < 420.0 { 10.0 } else { 18.0 }), Align2::LEFT_TOP, format!("단원 {} · {}", u + 1, crate::data::level_name(u)), bold(14.0), Color32::from_white_alpha(225));
                p.text(banner.left_top() + vec2(22.0, if col_w < 420.0 { 32.0 } else { 38.0 }), Align2::LEFT_TOP, unit.title, bold(if col_w < 420.0 { 21.0 } else { 23.0 }), WHITE);
                if col_w < 420.0 {
                    let tip_w = if !crate::tips::of(u).is_empty() && !paid_locked { p.layout_no_wrap("요점 보기 ›".into(), bold(12.0), WHITE).size().x + 10.0 } else { 0.0 };
                    let g = fit_plain(p, unit.desc, 12.0, 10.0, Color32::from_white_alpha(235), banner.width() - 44.0 - tip_w);
                    p.galley(banner.left_top() + vec2(22.0, 62.0), g, Color32::from_white_alpha(235));
                } else {
                    p.text(banner.right_center() + vec2(-22.0, 0.0), Align2::RIGHT_CENTER, unit.desc, font(14.0), Color32::from_white_alpha(235));
                }
                let doneu = self.p.done[u] as usize;
                p.text(
                    banner.right_top() + vec2(-22.0, 16.0),
                    Align2::RIGHT_TOP,
                    if paid_locked { "전체 열기".to_string() } else { format!("{}/{}", doneu, LESSONS_PER_UNIT) },
                    bold(14.0),
                    Color32::from_white_alpha(225),
                );
                if !crate::tips::of(u).is_empty() && !paid_locked {
                    let p = ui.painter();
                    let tip_pos = if col_w < 420.0 { banner.right_bottom() + vec2(-22.0, -18.0) } else { banner.right_bottom() + vec2(-22.0, -14.0) };
                    p.text(tip_pos, Align2::RIGHT_CENTER, "요점 보기 ›", bold(12.0), Color32::from_white_alpha(230));
                }
                if banner_tap.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if paid_locked {
                        self.show_paywall = true;
                    } else if !crate::tips::of(u).is_empty() {
                        self.tip_unit = Some((u, false));
                    }
                }
                ui.add_space(26.0);
                let sign = if u % 2 == 0 { -1.0 } else { 1.0 };
                let offsets = [0.0, 62.0, 96.0, 62.0, 0.0];
                let mut prev_node: Option<Pos2> = None;
                for l in 0..LESSONS_PER_UNIT {
                    let (row, _) = ui.allocate_exact_size(vec2(full, 100.0), Sense::hover());
                    let c = Pos2::new(left + col_w / 2.0 + sign * offsets[l], row.center().y);
                    let state = if paid_locked {
                        0
                    } else if l < doneu {
                        1
                    } else if current == Some((u, l)) {
                        2
                    } else {
                        0
                    };
                    let node = Rect::from_center_size(c, vec2(78.0, 78.0));
                    if state == 2 && self.scroll_to_current {
                        self.scroll_to_current = false;
                        if u == 0 {
                            // the first unit sits right under the 오늘 할 일 card: show the top of the page
                            ui.scroll_to_rect(Rect::from_min_size(ui.max_rect().min, vec2(1.0, 1.0)), Some(Align::Min));
                        } else {
                            // only as far as needed: a lesson already on screen stays put
                            ui.scroll_to_rect(node.expand(60.0), None);
                        }
                    }
                    let resp = ui.interact(node, ui.scope_id().with(("node", u, l)), Sense::click());
                    let p = ui.painter();
                    let r = 36.0;
                    let (face, edge) = match state {
                        0 => (locked(), darken(locked(), 0.85)),
                        _ => (color, darken(color, 0.78)),
                    };
                    let pressed = resp.is_pointer_button_down_on() && state != 0;
                    let lift = if pressed { 6.0 } else { 0.0 };
                    // dotted path from the previous node (only the middle part, clear of both nodes)
                    if let Some(pc) = prev_node {
                        for k in 0..4 {
                            let t = 0.36 + 0.093 * k as f32;
                            let dot = pc + (c - pc) * t;
                            p.circle_filled(dot, 3.0, if state == 0 { track() } else { lighten(color, 0.45) });
                        }
                    }
                    prev_node = Some(c);
                    if state == 2 {
                        // ring
                        let mut ring = diamond_points(c + vec2(0.0, 3.0), r + 13.0, 1.45);
                        ring.push(ring[0]);
                        p.add(egui::Shape::line(ring.clone(), Stroke::new(5.0, track())));
                        // the first quarter of the ring, in the unit's colour
                        let part: Vec<Pos2> = ring[30..].iter().chain(ring[..1].iter()).copied().collect();
                        p.add(egui::Shape::line(part, Stroke::new(5.0, color)));
                    }
                    let _ = edge;
                    if state == 0 {
                        // locked: a quiet outline instead of a heavy grey block
                        let mut outline = diamond_points(c, r + 1.0, 1.4);
                        p.add(egui::Shape::convex_polygon(outline.clone(), surface(), Stroke::NONE));
                        outline.push(outline[0]);
                        p.add(egui::Shape::line(outline, Stroke::new(2.0, border())));
                    } else {
                        paint_diamond(p, c + vec2(0.0, 6.0), r + 3.0, Color32::from_rgba_unmultiplied(40, 44, 90, if is_dark() { 60 } else { 24 }));
                        let fc = if resp.hovered() { lighten(face, 0.08) } else { face };
                        paint_diamond(p, c + vec2(0.0, lift), r + 3.0, fc);
                    }
                    let ic = c + vec2(0.0, lift);
                    let review = l == LESSONS_PER_UNIT - 1;
                    match state {
                        1 => {
                            if review {
                                paint_trophy(p, ic, 38.0, GOLD);
                            } else {
                                paint_check(p, ic, 32.0, WHITE, 7.0);
                            }
                        }
                        2 => {
                            if review {
                                paint_trophy(p, ic, 38.0, WHITE);
                            } else {
                                paint_star(p, ic, 18.0, WHITE);
                            }
                        }
                        _ => {
                            if review {
                                paint_trophy(p, ic, 38.0, faint());
                            } else {
                                paint_lock(p, ic, 30.0, faint());
                            }
                        }
                    }
                    if state == 2 {
                        let bob = (now * 3.0).sin() as f32 * 3.0;
                        let label = if l == 0 && u == 0 && self.p.lessons_done == 0 { "시작하기" } else { "시작" };
                        let g = p.layout_no_wrap(label.into(), bold(15.0), color);
                        let br = Rect::from_center_size(c + vec2(0.0, -r - 34.0 + bob), g.size() + vec2(26.0, 18.0));
                        p.rect_filled(br.translate(vec2(0.0, 3.0)), CornerRadius::same(10), border());
                        p.rect_filled(br, CornerRadius::same(10), surface());
                        p.rect_stroke(br, CornerRadius::same(10), Stroke::new(2.0, border()), StrokeKind::Inside);
                        let tip = br.center_bottom();
                        p.add(egui::Shape::convex_polygon(
                            vec![tip + vec2(-8.0, -1.0), tip + vec2(8.0, -1.0), tip + vec2(0.0, 8.0)],
                            surface(),
                            Stroke::NONE,
                        ));
                        p.line_segment([tip + vec2(-8.0, 0.0), tip + vec2(0.0, 8.0)], Stroke::new(2.0, border()));
                        p.line_segment([tip + vec2(8.0, 0.0), tip + vec2(0.0, 8.0)], Stroke::new(2.0, border()));
                        p.galley(br.center() - g.size() / 2.0, g, color);
                    }
                    // mascot beside the path
                    if l == 2 && (state != 0 || (u == 0 && !paid_locked)) {
                        let mc = Pos2::new(left + col_w / 2.0 - sign * 150.0, row.center().y + 10.0);
                        paint_mascot(p, mc, 34.0, state == 1);
                    }
                    let hover = if review { "단원 복습 · +20 XP" } else { "레슨 · +10 XP" };
                    let resp = if paid_locked {
                        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("전체 단원 열기")
                    } else if state != 0 {
                        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("{} {}/{} · {}", unit.title, l + 1, LESSONS_PER_UNIT, hover))
                    } else {
                        resp.on_hover_text("앞의 레슨을 먼저 끝내세요")
                    };
                    if resp.clicked() {
                        if paid_locked {
                            self.show_paywall = true;
                        } else if state == 0 {
                            locked_click = true;
                        } else {
                            start = Some((u, l));
                        }
                    }
                }
                ui.add_space(30.0);
            }
            let (row, _) = ui.allocate_exact_size(vec2(full, 80.0), Sense::hover());
            ui.painter().text(row.center(), Align2::CENTER_CENTER, "새 단원이 곧 추가될 예정이에요", font(15.0), muted());
            if let Some((u, l)) = start {
                self.try_start(u, l, now);
            }
            if locked_click {
                self.toast("앞의 레슨을 먼저 끝내야 열려요", now);
            }
        });
    }
}
