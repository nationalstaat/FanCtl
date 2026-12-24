//! Composants dessines a la main : jauge circulaire sobre, curseur PWM, editeur de courbe, etc.

use crate::config::Curve;
use crate::theme::*;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::collections::VecDeque;
use std::f32::consts::PI;

fn arc_points(center: Pos2, radius: f32, start: f32, sweep: f32, steps: usize) -> Vec<Pos2> {
    let steps = steps.max(2);
    (0..=steps)
        .map(|i| {
            let a = start + sweep * i as f32 / steps as f32;
            pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

/// Jauge annulaire 270°, fine et sans halo. Le centre affiche une icone de ventilateur
/// qui tourne a `spin` radians, au-dessus de la valeur (`pct = None` affiche `big`, ex. "AUTO").
pub fn gauge(ui: &mut Ui, size: f32, pct: Option<f32>, big: &str, sub: &str, color: Color32, spin: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.5 - 9.0;
    let thick = (size * 0.06).clamp(5.5, 8.0);
    let start = 0.75 * PI;
    let sweep = 1.5 * PI;
    let cap = thick * 0.5;

    // Piste
    let track_pts = arc_points(c, r, start, sweep, 96);
    p.add(Shape::line(track_pts.clone(), Stroke::new(thick, TRACK)));
    p.circle_filled(track_pts[0], cap, TRACK);
    p.circle_filled(*track_pts.last().unwrap(), cap, TRACK);

    // Arc actif
    if let Some(v) = pct {
        let frac = (v / 100.0).clamp(0.0, 1.0);
        if frac > 0.004 {
            let steps = ((96.0 * frac).ceil() as usize).max(2);
            let pts = arc_points(c, r, start, sweep * frac, steps);
            p.add(Shape::line(pts.clone(), Stroke::new(thick, color)));
            p.circle_filled(pts[0], cap, color);
            p.circle_filled(*pts.last().unwrap(), cap, color);
        }
    }

    // Icone ventilateur animee : 5 pales autour d'un moyeu sombre, dans un anneau discret.
    let icon_c = pos2(c.x, c.y - size * 0.175);
    let ir = size * 0.086;
    p.circle_stroke(icon_c, ir * 1.16, Stroke::new(1.0, Color32::from_white_alpha(34)));
    for i in 0..5 {
        let a = spin + std::f32::consts::TAU * i as f32 / 5.0;
        let d = pos2(icon_c.x + a.cos() * ir * 0.50, icon_c.y + a.sin() * ir * 0.50);
        p.circle_filled(d, ir * 0.38, color);
    }
    p.circle_filled(icon_c, ir * 0.27, Color32::from_rgb(16, 19, 25));

    // Textes centraux
    let y_big = c.y + size * 0.065;
    let y_sub = c.y + size * 0.215;
    let big_size = if pct.is_some() { size * 0.235 } else { size * 0.15 };
    p.text(
        pos2(c.x, y_big),
        Align2::CENTER_CENTER,
        big,
        display(big_size),
        if pct.is_some() { TEXT } else { color },
    );
    if !sub.is_empty() {
        p.text(pos2(c.x, y_sub), Align2::CENTER_CENTER, sub, text(size * 0.082), MUTED);
    }
    resp
}

pub fn sparkline(ui: &mut Ui, size: egui::Vec2, data: &VecDeque<f32>, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if data.len() < 2 || rect.width() < 4.0 {
        return resp;
    }
    let p = ui.painter();
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for &v in data {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let pad = ((hi - lo) * 0.18).max(0.8);
    lo -= pad;
    hi += pad;
    let n = data.len();
    let pts: Vec<Pos2> = data
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = rect.left() + rect.width() * i as f32 / (n - 1) as f32;
            let y = rect.bottom() - (v - lo) / (hi - lo) * rect.height();
            pos2(x, y)
        })
        .collect();

    // Aire degradee : la couleur s'efface vers le bas.
    let top_col = color.gamma_multiply(0.24);
    let bot_col = color.gamma_multiply(0.0);
    let mut mesh = Mesh::default();
    for (i, pt) in pts.iter().enumerate() {
        mesh.colored_vertex(*pt, top_col);
        mesh.colored_vertex(pos2(pt.x, rect.bottom()), bot_col);
        if i > 0 {
            let a = (i as u32 - 1) * 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(pts.clone(), Stroke::new(1.6, color)));
    if let Some(last) = pts.last() {
        p.circle_filled(*last, 2.6, color);
    }
    resp
}

/// Controle segmente pleine largeur, facon controle moderne : piste commune, segment actif sureleve.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let width = ui.available_width().max(120.0);
    let h = 32.0;
    let pad = 3.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), SURFACE_1);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let n = options.len().max(1);
    let seg_w = (rect.width() - pad * 2.0) / n as f32;
    let font = text(12.5);
    for (i, label) in options.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + pad + seg_w * i as f32, rect.top() + pad),
            vec2(seg_w, rect.height() - pad * 2.0),
        );
        let resp = ui.interact(r, ui.scope_id().with(("seg", i)), Sense::click());
        let sel = i == selected;
        let hovered = resp.hovered();
        let p = ui.painter();
        if sel {
            p.rect_filled(r, CornerRadius::same(8), SURFACE_2);
            p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, BORDER_HI), StrokeKind::Inside);
        } else if hovered {
            p.rect_filled(r, CornerRadius::same(8), Color32::from_rgba_unmultiplied(255, 255, 255, 8));
        }
        let fg = if sel || hovered { TEXT } else { MUTED };
        p.text(r.center(), Align2::CENTER_CENTER, *label, font.clone(), fg);
        if resp.clicked() {
            clicked = Some(i);
        }
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

pub fn pill(ui: &mut Ui, label: &str, dot: Option<Color32>, fg: Color32, bg: Color32, border: Color32) -> Response {
    let font = text(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), fg);
    let dot_w = if dot.is_some() { 12.0 } else { 0.0 };
    let w = galley.size().x + 20.0 + dot_w;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let p = ui.painter();
    let r = CornerRadius::same(12);
    p.rect_filled(rect, r, bg);
    p.rect_stroke(rect, r, Stroke::new(1.0, border), StrokeKind::Inside);
    let mut x = rect.left() + 10.0;
    if let Some(dc) = dot {
        p.circle_filled(pos2(x + 3.0, rect.center().y), 3.0, dc);
        x += dot_w;
    }
    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, font, fg);
    resp
}

/// Bouton secondaire discret. Retourne true si clique.
pub fn ghost_button(ui: &mut Ui, text_str: &str, accent: Color32) -> bool {
    let font = text(12.5);
    let galley = ui.painter().layout_no_wrap(text_str.to_owned(), font.clone(), TEXT);
    let w = galley.size().x + 26.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let p = ui.painter();
    let r = CornerRadius::same(8);
    let hovered = resp.hovered();
    p.rect_filled(rect, r, if hovered { SURFACE_2 } else { SURFACE_1 });
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, if hovered { accent.gamma_multiply(0.85) } else { BORDER }),
        StrokeKind::Inside,
    );
    p.text(rect.center(), Align2::CENTER_CENTER, text_str, font, if hovered { TEXT } else { Color32::from_rgb(214, 220, 230) });
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Bouton principal : fond accent, texte sombre.
pub fn primary_button(ui: &mut Ui, text_str: &str, accent: Color32) -> bool {
    let font = text(12.5);
    let galley = ui.painter().layout_no_wrap(text_str.to_owned(), font.clone(), INK);
    let w = galley.size().x + 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let p = ui.painter();
    let r = CornerRadius::same(8);
    let hovered = resp.hovered();
    let fill = if hovered { lerp_color(accent, Color32::WHITE, 0.14) } else { accent };
    p.rect_filled(rect, r, fill);
    p.text(rect.center(), Align2::CENTER_CENTER, text_str, font, INK);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Curseur 0..100 % : reponse immediate, pas d'animation. Retourne true si la valeur change.
pub fn slider_pwm(ui: &mut Ui, value: &mut f32, accent: Color32) -> bool {
    let width = ui.available_width().max(140.0);
    let h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click_and_drag());
    let mut changed = false;
    let pad = 8.0;
    let x0 = rect.left() + pad;
    let x1 = rect.right() - pad;
    if (resp.dragged() || resp.clicked()) && x1 > x0 {
        if let Some(pos) = ui.ctx().pointer_interact_pos() {
            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let nv = (t * 100.0).round();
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
    let t = (*value / 100.0).clamp(0.0, 1.0);
    let hx = x0 + (x1 - x0) * t;
    if t > 0.002 {
        let fill = Rect::from_min_max(pos2(x0, cy - 2.0), pos2(hx, cy + 2.0));
        p.rect_filled(fill, CornerRadius::same(2), accent);
    }
    let active = resp.hovered() || resp.dragged();
    if active {
        p.circle_filled(pos2(hx, cy), 11.0, accent.gamma_multiply(0.24));
    }
    p.circle_filled(pos2(hx, cy + 1.0), 7.5, Color32::from_black_alpha(70));
    p.circle_filled(pos2(hx, cy), 7.0, Color32::from_rgb(244, 246, 250));
    if active {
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
    if resp.drag_started() || resp.clicked() {
        if let Some(pos) = pointer {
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
                    let lo = if idx == 0 { t_min } else { curve.points[idx - 1][0] + 1.5 };
                    let hi = if idx + 1 == n { t_max } else { curve.points[idx + 1][0] - 1.5 };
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
    p.rect_filled(rect, CornerRadius::same(10), GLASS_INSET);
    p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, BORDER), StrokeKind::Inside);

    let grid = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    for t in [20.0f32, 40.0, 60.0, 80.0, 100.0] {
        let x = x_of(t);
        p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, grid));
        p.text(pos2(x, rect.bottom() - 9.0), Align2::CENTER_CENTER, format!("{:.0}°", t), text(9.5), FAINT);
    }
    for pct in [0.0f32, 25.0, 50.0, 75.0, 100.0] {
        let y = y_of(pct);
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, grid));
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{:.0}", pct), text(9.5), FAINT);
    }

    // Aire + courbe
    let mut line: Vec<Pos2> = Vec::with_capacity(64);
    for i in 0..=60 {
        let t = t_min + (t_max - t_min) * i as f32 / 60.0;
        line.push(pos2(x_of(t), y_of(curve.eval(t))));
    }
    let mut area = line.clone();
    area.push(pos2(plot.right(), plot.bottom()));
    area.push(pos2(plot.left(), plot.bottom()));
    p.add(Shape::Path(egui::epaint::PathShape {
        points: area,
        closed: true,
        fill: accent.gamma_multiply(0.14),
        stroke: egui::epaint::PathStroke::NONE,
    }));
    p.add(Shape::line(line, Stroke::new(2.0, accent)));

    // Repere de temperature live
    if let Some(t) = live_temp {
        if t > t_min && t < t_max {
            let x = x_of(t);
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, Color32::from_white_alpha(64)));
            let y = y_of(curve.eval(t));
            p.circle_filled(pos2(x, y), 5.5, Color32::from_black_alpha(90));
            p.circle_filled(pos2(x, y), 3.6, Color32::from_rgb(244, 246, 250));
        }
    }

    // Points
    for (i, pt) in curve.points.iter().enumerate() {
        let c = pos2(x_of(pt[0]), y_of(pt[1]));
        let active = dragging == Some(i) || resp.hover_pos().map_or(false, |h| h.distance(c) <= 12.0);
        if active {
            p.circle_filled(c, 11.0, accent.gamma_multiply(0.26));
        }
        p.circle_filled(c, 5.6, accent);
        p.circle_filled(c, 2.4, Color32::from_rgb(12, 14, 19));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}
