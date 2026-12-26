//! Contrôles de régulation et tracés de télémétrie.
use crate::config::Curve;
use crate::theme::*;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
pub enum Glyph {
    Picture,
    Reset,
    Report,
    Chip,
    Pulse,
    Temp,
    Shield,
    Auto,
    Manual,
    Curve,
    Grid,
    List,
}

pub fn glyph(p: &egui::Painter, icon: Glyph, c: Pos2, color: Color32) {
    let v = |x, y| c + vec2(x, y);
    let pen = Stroke::new(1.45, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| v(x, y)).collect(), pen));
    };
    let outline = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_center_size(v(x, y), vec2(w, h)),
            1.4,
            pen,
            StrokeKind::Middle,
        );
    };
    match icon {
        Glyph::Picture => {
            outline(0.0, 0.0, 14.0, 12.0);
            p.circle_filled(v(-3.0, -2.0), 1.3, color);
            line(&[(-6.0, 4.0), (-2.0, 0.5), (0.0, 2.0), (3.0, -1.0), (7.0, 3.0)]);
        }
        Glyph::Reset | Glyph::Auto => {
            p.add(Shape::line(
                (0..=32)
                    .map(|i| c + egui::Vec2::angled(-2.75 + i as f32 * 0.17) * 6.0)
                    .collect(),
                pen,
            ));
            line(&[(-6.0, -6.5), (-6.0, -1.5), (-1.0, -1.5)]);
            if matches!(icon, Glyph::Auto) {
                p.circle_filled(c, 1.4, color);
            }
        }
        Glyph::Report => {
            line(&[
                (-5.0, -7.0),
                (1.0, -7.0),
                (5.0, -3.0),
                (5.0, 7.0),
                (-5.0, 7.0),
                (-5.0, -7.0),
            ]);
            line(&[(1.0, -7.0), (1.0, -3.0), (5.0, -3.0)]);
            for y in [0.0, 3.0] {
                line(&[(-2.7, y), (2.7, y)]);
            }
        }
        Glyph::Shield => {
            line(&[
                (0.0, -7.0),
                (6.0, -4.5),
                (5.5, 2.0),
                (4.0, 4.5),
                (0.0, 7.0),
                (-4.0, 4.5),
                (-5.5, 2.0),
                (-6.0, -4.5),
                (0.0, -7.0),
            ]);
            line(&[(-2.5, -0.5), (-0.5, 1.5), (2.7, -2.0)]);
        }
        Glyph::Chip => {
            outline(0.0, 0.0, 10.0, 10.0);
            outline(0.0, 0.0, 4.0, 4.0);
            for t in [-3.0, 0.0, 3.0] {
                for s in [-1.0, 1.0] {
                    line(&[(t, s * 5.0), (t, s * 7.5)]);
                    line(&[(s * 5.0, t), (s * 7.5, t)]);
                }
            }
        }
        Glyph::Pulse => line(&[
            (-8.0, 0.0),
            (-4.0, 0.0),
            (-1.5, -6.0),
            (2.0, 6.0),
            (4.0, 0.0),
            (8.0, 0.0),
        ]),
        Glyph::Temp => {
            p.circle_stroke(v(0.0, 4.0), 3.2, pen);
            line(&[
                (-2.0, 1.5),
                (-2.0, -5.5),
                (-1.0, -7.0),
                (1.0, -7.0),
                (2.0, -5.5),
                (2.0, 1.5),
            ]);
            line(&[(0.0, -2.0), (0.0, 4.0)]);
            line(&[(4.0, -4.0), (7.0, -4.0)]);
        }
        Glyph::Manual => {
            for y in [-3.0, 3.0] {
                line(&[(-7.0, y), (y - 2.0, y)]);
                line(&[(y + 2.0, y), (7.0, y)]);
                p.circle_stroke(v(y, y), 2.0, pen);
            }
        }
        Glyph::Curve => {
            line(&[(-7.0, 5.0), (-2.0, 3.0), (2.0, -2.0), (7.0, -5.0)]);
            for (x, y) in [(-7.0, 5.0), (-2.0, 3.0), (2.0, -2.0), (7.0, -5.0)] {
                p.circle_filled(v(x, y), 1.6, color);
            }
        }
        Glyph::Grid => {
            for x in [-4.0, 4.0] {
                for y in [-4.0, 4.0] {
                    outline(x, y, 5.0, 5.0);
                }
            }
        }
        Glyph::List => {
            for y in [-5.0, 0.0, 5.0] {
                p.circle_filled(v(-6.0, y), 1.15, color);
                line(&[(-2.5, y), (7.0, y)]);
            }
        }
    }
}

pub fn symbol(ui: &mut Ui, icon: Glyph, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    glyph(ui.painter(), icon, r.center(), color);
}

fn area(p: &egui::Painter, pts: &[Pos2], bottom: f32, color: Color32) {
    let mut mesh = Mesh::default();
    for (i, &pt) in pts.iter().enumerate() {
        mesh.colored_vertex(pt, color.gamma_multiply(0.21));
        mesh.colored_vertex(pos2(pt.x, bottom), Color32::TRANSPARENT);
        if i > 0 {
            let a = (i as u32 - 1) * 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
    }
    p.add(Shape::mesh(mesh));
}

pub fn trend(ui: &mut Ui, size: egui::Vec2, data: Option<&VecDeque<f32>>, color: Color32, rpm: bool) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    if rpm {
        for t in [0.0, 0.5, 1.0] {
            p.hline(
                rect.x_range(),
                rect.top() + t * rect.height(),
                Stroke::new(1.0, Color32::from_white_alpha(16)),
            );
        }
    }
    let Some(data) = data.filter(|d| d.len() >= 2) else {
        return;
    };
    let min = data.iter().copied().fold(f32::INFINITY, f32::min);
    let max = data.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (max - min).max(if rpm { 45.0 } else { 2.0 });
    let pts: Vec<_> = data
        .iter()
        .enumerate()
        .map(|(i, &y)| {
            let x = rect.left() + (rect.width() - 4.0) * i as f32 / (data.len() - 1) as f32;
            pos2(
                x,
                rect.center().y - (y - (min + max) * 0.5) / span * rect.height() * 0.79,
            )
        })
        .collect();
    area(p, &pts, rect.bottom(), color);
    let mut i = pts.len() - 1;
    if let Some(pos) = resp.hover_pos() {
        i = (((pos.x - rect.left()) / (rect.width() - 4.0)).clamp(0.0, 1.0) * i as f32).round() as usize;
        p.vline(pts[i].x, rect.y_range(), Stroke::new(1.0, BORDER_HI));
        resp.on_hover_ui_at_pointer(|ui| {
            let fmt = |v: f32| {
                if rpm {
                    format!("{v:.0} tr/min")
                } else {
                    format!("{v:.1} °C").replace('.', ",")
                }
            };
            ui.label(egui::RichText::new(fmt(data[i])).font(display(15.0)));
            ui.label(format!("Min. {}   ·   Max. {}", fmt(min), fmt(max)));
        });
    }
    p.circle_filled(pts[i], 5.0, color.gamma_multiply(0.17));
    p.circle_filled(pts[i], 2.4, color);
    p.add(Shape::line(pts, Stroke::new(if rpm { 1.8 } else { 1.4 }, color)));
}

pub fn segmented(
    ui: &mut Ui,
    options: &[&str],
    icons: &[Glyph],
    selected: usize,
    color: Color32,
) -> Option<usize> {
    let mut clicked = None;
    let width = ui.available_width();
    let (rect, base) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 9, INSET);
    p.rect_stroke(rect, 9, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let seg_w = (rect.width() - 6.0) / options.len() as f32;
    for (i, label) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(3.0 + seg_w * i as f32, 3.0), vec2(seg_w, 30.0));
        let resp = ui
            .interact(r, base.id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let sel = i == selected;
        let fg = if sel {
            color
        } else if resp.hovered() {
            TEXT
        } else {
            MUTED
        };
        if sel || resp.hovered() {
            p.rect_filled(r, 6, if sel { lerp_color(CARD, color, 0.13) } else { SURFACE_1 });
        }
        if resp.has_focus() || sel {
            p.rect_stroke(
                r,
                6,
                Stroke::new(
                    1.0,
                    if resp.has_focus() {
                        color
                    } else {
                        color.gamma_multiply(0.28)
                    },
                ),
                StrokeKind::Inside,
            );
        }
        let font = display(13.0);
        let mut center = r.center();
        if let Some(&icon) = icons.get(i) {
            let w = p.layout_no_wrap(label.to_string(), font.clone(), fg).size().x;
            if w + 36.0 < seg_w {
                glyph(p, icon, center - vec2(w * 0.5 + 4.0, 0.0), fg);
                center.x += 11.0;
            }
        }
        p.text(center, Align2::CENTER_CENTER, *label, font, fg);
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub fn action(ui: &mut Ui, label: &str, icon: Option<Glyph>, primary: bool, accent: Color32) -> bool {
    let font = display(13.0);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT)
        .size()
        .x;
    let extra = if icon.is_some() { 23.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w + 26.0 + extra, 34.0), Sense::click());
    let p = ui.painter();
    let active = resp.hovered() || resp.has_focus();
    let fill = match (primary, active) {
        (true, true) => lerp_color(accent, TEXT, 0.18),
        (true, false) => accent,
        (false, true) => SURFACE_2,
        (false, false) => SURFACE_1,
    };
    let fg = if primary { INK } else { TEXT };
    p.rect_filled(rect, 8, fill);
    p.rect_stroke(
        rect,
        8,
        Stroke::new(1.0, if active { accent } else { BORDER_HI }),
        StrokeKind::Inside,
    );
    if let Some(g) = icon {
        glyph(p, g, rect.left_center() + vec2(21.0, 0.0), fg);
    }
    p.text(
        rect.center() + vec2(extra * 0.5, 0.0),
        Align2::CENTER_CENTER,
        label,
        font,
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn ghost_button(ui: &mut Ui, label: &str, accent: Color32) -> bool {
    action(ui, label, None, false, accent)
}

/// Curseur 0..100 % : reponse immediate, pas d'animation. Retourne true si la valeur change.
pub fn slider_pwm(ui: &mut Ui, value: &mut f32, limits: (f32, f32), accent: Color32) -> bool {
    let width = ui.available_width().max(140.0);
    let h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click_and_drag());
    let mut changed = false;
    let pad = 8.0;
    let x0 = rect.left() + pad;
    let x1 = rect.right() - pad;
    if resp.clicked() || resp.drag_started() {
        resp.request_focus();
    }
    if resp.has_focus() {
        let step = ui.input_mut(|i| {
            let right = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight);
            let left = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft);
            right as i32 - left as i32
        });
        if step != 0 {
            let next = (*value + step as f32).clamp(limits.0, limits.1);
            changed = next != *value;
            *value = next;
        }
    }
    if (resp.dragged() || resp.clicked()) && x1 > x0 {
        if let Some(pos) = ui.ctx().pointer_interact_pos() {
            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let nv = (limits.0 + t * (limits.1 - limits.0)).round();
            if (nv - *value).abs() > 0.01 {
                *value = nv;
                changed = true;
            }
        }
    }
    let p = ui.painter();
    let cy = rect.center().y;
    let track = Rect::from_min_max(pos2(x0, cy - 2.0), pos2(x1, cy + 2.0));
    p.rect_filled(track, CornerRadius::same(2), TRACK);
    let t = ((*value - limits.0) / (limits.1 - limits.0)).clamp(0.0, 1.0);
    let hx = x0 + (x1 - x0) * t;
    if t > 0.002 {
        let fill = Rect::from_min_max(pos2(x0, cy - 2.0), pos2(hx, cy + 2.0));
        p.rect_filled(fill, CornerRadius::same(2), accent);
    }
    let active = resp.hovered() || resp.dragged() || resp.has_focus();
    if active {
        p.circle_filled(pos2(hx, cy), 11.0, accent.gamma_multiply(0.24));
    }
    p.circle_filled(pos2(hx, cy + 1.0), 7.5, Color32::from_black_alpha(70));
    p.circle_filled(pos2(hx, cy), 7.0, Color32::from_rgb(244, 246, 250));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// Editeur de courbe temperature -> duty, avec points deplacables a la souris.
pub fn curve_editor(ui: &mut Ui, curve: &mut Curve, live_temp: Option<f32>, accent: Color32) -> bool {
    let width = ui.available_width().max(240.0);
    let height = 126.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let mut changed = false;

    let plot = Rect::from_min_max(
        pos2(rect.left() + 32.0, rect.top() + 10.0),
        pos2(rect.right() - 12.0, rect.bottom() - 22.0),
    );
    let t_min = 20.0f32;
    let t_max = 100.0f32;
    let x_of = |t: f32| plot.left() + (t - t_min) / (t_max - t_min) * plot.width();
    let y_of = |pct: f32| plot.bottom() - (pct / 100.0) * plot.height();
    let temp_of = |x: f32| t_min + ((x - plot.left()) / plot.width()).clamp(0.0, 1.0) * (t_max - t_min);
    let pct_of = |y: f32| ((plot.bottom() - y) / plot.height()).clamp(0.0, 1.0) * 100.0;

    // Glisser-deposer d'un point : index memorise dans la memoire egui.
    let drag_id = ui.scope_id().with("curve_drag");
    let pointer = resp.interact_pointer_pos();
    if resp.drag_started() {
        if let Some(pos) = pointer {
            let pos = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let mut best: Option<(usize, f32)> = None;
            for (i, pt) in curve.points.iter().enumerate() {
                let d = pos2(x_of(pt[0]), y_of(pt[1])).distance(pos);
                if best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((i, d));
                }
            }
            if let Some((i, d)) = best {
                if d <= 26.0 {
                    ui.ctx().data_mut(|m| m.insert_temp(drag_id, i));
                }
            }
        }
    }
    if resp.dragged() {
        if let Some(pos) = pointer {
            if let Some(idx) = ui.ctx().data(|m| m.get_temp::<usize>(drag_id)) {
                if idx < curve.points.len() {
                    let n = curve.points.len();
                    let lo = if idx == 0 {
                        t_min
                    } else {
                        curve.points[idx - 1][0] + 1.5
                    };
                    let hi = if idx + 1 == n {
                        t_max
                    } else {
                        curve.points[idx + 1][0] - 1.5
                    };
                    let t = temp_of(pos.x).clamp(lo.min(hi), hi.max(lo));
                    let pct = pct_of(pos.y).clamp(0.0, 100.0);
                    let pt = &mut curve.points[idx];
                    if (pt[0] - t).abs() > 0.01 || (pt[1] - pct).abs() > 0.01 {
                        pt[0] = (t * 2.0).round() / 2.0;
                        pt[1] = pct.round();
                        changed = true;
                    }
                }
            }
        }
    }
    if resp.drag_stopped() {
        ui.ctx().data_mut(|m| m.remove::<usize>(drag_id));
    }
    let dragging = ui.ctx().data(|m| m.get_temp::<usize>(drag_id));

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), INSET);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );

    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    for t in [20.0f32, 40.0, 60.0, 80.0, 100.0] {
        let x = x_of(t);
        p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, grid));
        p.text(
            pos2(x, rect.bottom() - 9.0),
            Align2::CENTER_CENTER,
            format!("{:.0}°", t),
            text(9.5),
            FAINT,
        );
    }
    for pct in [0.0f32, 25.0, 50.0, 75.0, 100.0] {
        let y = y_of(pct);
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, grid));
        p.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.0}", pct),
            text(9.5),
            FAINT,
        );
    }

    // Aire + courbe
    let mut line: Vec<Pos2> = Vec::with_capacity(64);
    for i in 0..=60 {
        let t = t_min + (t_max - t_min) * i as f32 / 60.0;
        line.push(pos2(x_of(t), y_of(curve.eval(t))));
    }
    area(p, &line, plot.bottom(), accent);
    p.add(Shape::line(line, Stroke::new(2.0, accent)));

    // Repere de temperature live
    if let Some(t) = live_temp {
        if t > t_min && t < t_max {
            let x = x_of(t);
            p.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, Color32::from_white_alpha(64)),
            );
            let y = y_of(curve.eval(t));
            p.circle_filled(pos2(x, y), 5.5, Color32::from_black_alpha(90));
            p.circle_filled(pos2(x, y), 3.6, Color32::from_rgb(244, 246, 250));
        }
    }

    // Points
    for (i, pt) in curve.points.iter().enumerate() {
        let c = pos2(x_of(pt[0]), y_of(pt[1]));
        let active =
            dragging == Some(i) || (dragging.is_none() && resp.hover_pos().is_some_and(|h| h.distance(c) <= 12.0));
        if active {
            p.circle_filled(c, 11.0, accent.gamma_multiply(0.26));
            let label = format!("{:.1} °C  ·  {:.0} %", pt[0], pt[1]).replace('.', ",");
            let center = pos2(
                c.x.clamp(rect.left() + 56.0, rect.right() - 56.0),
                if c.y < rect.center().y { c.y + 23.0 } else { c.y - 23.0 },
            );
            p.rect_filled(Rect::from_center_size(center, vec2(110.0, 23.0)), 5, TRACK);
            p.text(center, Align2::CENTER_CENTER, label, display(12.0), TEXT);
        }
        p.circle_filled(c, 5.6, accent);
        p.circle_filled(c, 2.4, Color32::from_rgb(12, 14, 19));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};

    fn frame(ctx: &egui::Context, events: Vec<Event>, draw: impl FnMut(&mut Ui)) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(344.0, 180.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, draw).textures_delta.clear();
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn manual_slider_responds_to_pointer_and_keys() {
        let ctx = egui::Context::default();
        let mut value = 20.0;
        let p = pos2(172.0, 17.0);
        let mut draw = |ui: &mut Ui| {
            slider_pwm(ui, &mut value, (0.0, 100.0), AMBER);
        };
        frame(&ctx, vec![], &mut draw);
        frame(&ctx, vec![Event::PointerMoved(p), button(p, true)], &mut draw);
        frame(&ctx, vec![button(p, false)], &mut draw);
        assert_eq!(value, 50.0);
        frame(
            &ctx,
            vec![Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            |ui| {
                slider_pwm(ui, &mut value, (0.0, 100.0), AMBER);
            },
        );
        assert_eq!(value, 51.0);
    }

    #[test]
    fn curve_drag_follows_the_point_at_press_even_after_a_large_move() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut curve = Curve::default();
        let mut draw = |ui: &mut Ui| {
            curve_editor(ui, &mut curve, None, COLD);
        };
        let start = pos2(182.0, 55.0);
        let end = pos2(182.0, 19.0);
        frame(&ctx, vec![], &mut draw);
        frame(&ctx, vec![Event::PointerMoved(start), button(start, true)], &mut draw);
        frame(&ctx, vec![Event::PointerMoved(end)], &mut draw);
        frame(&ctx, vec![button(end, false)], &mut draw);
        assert_eq!(curve.points[2], [60.0, 90.0]);
        assert_eq!(curve.points[1], [45.0, 32.0]);
    }
}
