//! Rotor et instrument PWM. Les deux textures sont partagées entre tous les canaux.
use crate::theme::*;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub struct Motion {
    phase: f32,
    omega: f32,
}

impl Motion {
    pub fn advance(&mut self, rpm: f32, pwm: Option<f32>, dt: f32) {
        // Le tachymètre prime, même à zéro. L'échelle visuelle évite l'effet stroboscopique.
        let load = if rpm >= 0.0 {
            rpm / 2400.0
        } else {
            pwm.unwrap_or_default() / 100.0
        };
        let target = if load > 0.0 {
            TAU * (0.12 + load.min(1.2) * 0.96)
        } else {
            0.0
        };
        let dt = dt.clamp(0.0, 0.1);
        self.omega += (target - self.omega) * (1.0 - (-7.0 * dt).exp());
        if self.omega < 0.01 {
            self.omega = 0.0;
        }
        self.phase = (self.phase + dt * self.omega) % TAU;
    }

    pub fn moving(&self) -> bool {
        self.omega > 0.0
    }
}

pub struct Artwork {
    logo: TextureHandle,
    blades: TextureHandle,
}

impl Artwork {
    pub fn new(ctx: &Context) -> Self {
        let logo = ColorImage::from_rgba_unmultiplied([96, 96], &crate::icon::rgba(96));
        let n = 192;
        let mut pixels = Vec::with_capacity(n * n);
        for y in 0..n {
            for x in 0..n {
                let coord = |a| (a as f32 + 0.5) * 2.0 / n as f32 - 1.0;
                pixels.push(blade(coord(x), coord(y)));
            }
        }
        Self {
            logo: ctx.load_texture("FanCtl", logo, TextureOptions::LINEAR),
            blades: ctx.load_texture("Rotor", ColorImage::new([n, n], pixels), TextureOptions::LINEAR),
        }
    }

    pub fn mark(&self, p: &Painter, c: Pos2, size: f32) {
        p.image(
            self.logo.id(),
            Rect::from_center_size(c, Vec2::splat(size)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    fn turbine(&self, p: &Painter, c: Pos2, r: f32, angle: f32) {
        // Bague extérieure, gorge, puis hélice sur fond creux.
        p.circle_filled(c + vec2(0.0, 2.0), r + 1.5, Color32::from_black_alpha(95));
        p.circle_filled(c, r, Color32::from_rgb(7, 10, 14));
        p.circle_stroke(c, r, Stroke::new(1.0, Color32::from_rgb(66, 75, 88)));
        p.circle_stroke(c, r - 2.0, Stroke::new(2.0, Color32::from_rgb(34, 41, 50)));
        let mut mesh = Mesh::with_texture(self.blades.id());
        mesh.add_rect_with_uv(
            Rect::from_center_size(c, Vec2::splat(1.87 * r)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        mesh.rotate(egui::emath::Rot2::from_angle(angle), c);
        p.add(Shape::mesh(mesh));

        // Reflet fixe sur les pales en mouvement et moyeu usiné.
        let hub = r * 0.31;
        let mut light = Mesh::default();
        for i in 0..=48 {
            let d = Vec2::angled(TAU * i as f32 / 48.0);
            let shine = ((-d.x - d.y) * 0.7).max(0.0);
            light.colored_vertex(c + d * hub, Color32::from_black_alpha(85));
            light.colored_vertex(c + d * (r - 3.0), Color32::from_white_alpha((shine * 38.0) as u8));
            if i > 0 {
                let a = i * 2;
                light.add_triangle(a - 2, a - 1, a);
                light.add_triangle(a, a - 1, a + 1);
            }
        }
        p.add(Shape::mesh(light));
        p.circle_filled(c, hub + 1.5, INSET);
        p.circle_filled(c, hub, TRACK);
        p.circle_filled(c + vec2(0.0, 0.6), hub - 1.0, CARD);
        p.circle_stroke(c, hub * 0.78, Stroke::new(0.75, BORDER));
        self.mark(p, c, hub * 1.09);
    }

    pub fn gauge(&self, ui: &mut Ui, size: f32, pwm: Option<f32>, color: Color32, motion: &Motion) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let p = ui.painter();
        let c = rect.center();
        let r = size * 0.5 - 4.0;
        let start = 0.73 * PI;
        let span = 1.54 * PI;
        let dir = |t: f32| Vec2::angled(start + t * span);
        let fraction = (pwm.unwrap_or_default() / 100.0).clamp(0.0, 1.0);
        let arc = |end: f32, width, tint| {
            let steps = ((end * 96.0).ceil() as usize).max(2);
            let points = (0..=steps)
                .map(|i| c + r * dir(end * i as f32 / steps as f32))
                .collect();
            p.add(Shape::line(points, Stroke::new(width, tint)));
            for t in [0.0, end] {
                p.circle_filled(c + r * dir(t), width / 2.0, tint);
            }
        };
        arc(1.0, 4.0, TRACK);
        if fraction > 0.0 {
            arc(fraction, 8.0, color.gamma_multiply(0.09));
            arc(fraction, 4.0, color);
            p.circle_filled(c + r * dir(fraction), 2.3, lerp_color(color, TEXT, 0.62));
        }
        for i in 0..=40 {
            let t = i as f32 / 40.0;
            let col = if t < fraction {
                color.gamma_multiply(0.6)
            } else {
                BORDER_HI
            };
            let len = if i % 4 == 0 { 4.0 } else { 2.0 };
            p.line_segment(
                [c + dir(t) * (r - 5.0), c + dir(t) * (r - 5.0 - len)],
                Stroke::new(1.1, col),
            );
        }
        self.turbine(p, c, r - 12.0, motion.phase);
        let label = pwm.map_or_else(|| "—".into(), |v| format!("{v:.0} %"));
        p.text(
            pos2(c.x, c.y + r - 3.0),
            Align2::CENTER_CENTER,
            label,
            display(15.0),
            color,
        );
        resp.on_hover_text(
            "Sortie PWM · rotation indicative selon les tr/min, ou le PWM si la vitesse est inconnue",
        );
    }
}

/// Profil polaire à sept pales. Les extrémités sont arrondies et le bord d'attaque biseauté.
fn blade(x: f32, y: f32) -> Color32 {
    let r = x.hypot(y);
    if !(0.24..1.0).contains(&r) {
        return Color32::TRANSPARENT;
    }
    let u = (r - 0.24) / 0.76;
    let angle = (y.atan2(x) + 0.85 * u - 0.36 * u * u) * 7.0 / TAU;
    let v = angle.rem_euclid(1.0);
    let bevel = ((u - 0.84).max(0.0) / 0.16).powi(3);
    let lo = 0.03 + 0.12 * bevel;
    let hi = 0.59 + 0.29 * (u * 2.0).sin() - 0.10 * bevel;
    let edge = (v - lo).min(hi - v) * r;
    let alpha = (edge.min(1.0 - r) * 65.0).clamp(0.0, 1.0);
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let highlight = (1.0 - t).powi(2) * 0.45 + 0.34 * u + 0.13 * (t * PI).sin();
    let mut col = lerp_color(
        Color32::from_rgb(24, 30, 40),
        Color32::from_rgb(149, 167, 186),
        highlight,
    );
    col = lerp_color(col, TEXT, 0.26 * (1.0 - edge / 0.03).clamp(0.0, 1.0));
    col.gamma_multiply(alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tachometer_has_priority_and_rotor_coasts_to_a_stop() {
        let mut m = Motion::default();
        m.advance(0.0, Some(100.0), 0.1);
        assert!(!m.moving());
        m.advance(-1.0, Some(60.0), 0.02);
        assert!(m.moving());
        let before = m.phase;
        m.advance(0.0, None, 0.02);
        assert!(m.phase > before);
        for _ in 0..100 {
            m.advance(0.0, None, 0.02);
        }
        assert!(!m.moving());
    }
}
