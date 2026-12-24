//! Icone FanCtl generee en pur Rust, partagee entre l'application (icone de fenetre),
//! build.rs (assets/icon.ico, ressource EXE) et l'installateur Windows.
//!
//! Dessin normalise dans [-1, 1] : carre arrondi graphite, liseré indigo discret,
//! rotor 5 pales indigo, moyeu sombre. Suréchantillonnage 4x4 puis moyenne de boite
//! pour des petits formats nets (16, 24, 32 px).

const ACCENT: [f32; 3] = [124.0, 143.0, 230.0];
const BG: [f32; 3] = [19.0, 22.0, 30.0];
const HUB: [f32; 3] = [11.0, 13.0, 18.0];

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Couleur d'un point normalise (u, v dans [-1, 1]) pour une resolution `size`.
/// Retourne (rgb, alpha).
fn sample(u: f32, v: f32, size: f32) -> ([f32; 3], f32) {
    // Carre arrondi : demi-cote 31/32, rayon de coin 14/32.
    const HALF: f32 = 31.0 / 32.0;
    const CORNER: f32 = 14.0 / 32.0;
    let qx = (u.abs() - (HALF - CORNER)).max(0.0);
    let qy = (v.abs() - (HALF - CORNER)).max(0.0);
    let dist = (qx * qx + qy * qy).sqrt() - CORNER;
    // Bord antialiase sur ~1 pixel de la resolution cible.
    let alpha = (0.5 - dist * size * 0.5).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let mut col = BG;

    // Liseré interieur : centre a 1,4 px du bord (base 64 px), epaisseur 2,2 px.
    let band = (dist + 1.4 / 32.0).abs();
    let ba = (1.1 / 32.0 - band).clamp(0.0, 1.0) * 0.42;
    if ba > 0.0 {
        col = mix(col, ACCENT, ba);
    }

    // Rotor : 5 pales disposees autour du moyeu.
    let petal_r = 10.0 / 32.0;
    let orbit = 14.6 / 32.0;
    for i in 0..5 {
        let a = std::f32::consts::TAU * i as f32 / 5.0 - std::f32::consts::FRAC_PI_2;
        let dx = a.cos() * orbit;
        let dy = a.sin() * orbit;
        let d = ((u - dx).powi(2) + (v - dy).powi(2)).sqrt();
        let pa = ((petal_r - d) * size * 0.5 + 0.5).clamp(0.0, 1.0);
        if pa > 0.0 {
            col = mix(col, ACCENT, pa);
        }
    }

    // Moyeu sombre.
    let hd = (u * u + v * v).sqrt();
    let ha = ((6.4 / 32.0 - hd) * size * 0.5 + 0.5).clamp(0.0, 1.0);
    if ha > 0.0 {
        col = mix(col, HUB, ha);
    }

    (col, alpha)
}

/// Rend l'icone carree `size` x `size` en RGBA 8 bits non-premultiplie (lignes de haut en bas).
pub fn rgba(size: u32) -> Vec<u8> {
    let size = size.max(8);
    let s = size as f32;
    let ss = if size <= 64 { 4 } else { 2 };
    let inv = 1.0 / (ss * ss) as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4]; // r, g, b premultiplies + alpha
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = (x as f32 + (sx as f32 + 0.5) / ss as f32) / s;
                    let fy = (y as f32 + (sy as f32 + 0.5) / ss as f32) / s;
                    let u = fx * 2.0 - 1.0;
                    let v = fy * 2.0 - 1.0;
                    let (col, a) = sample(u, v, s);
                    acc[0] += col[0] * a;
                    acc[1] += col[1] * a;
                    acc[2] += col[2] * a;
                    acc[3] += a;
                }
            }
            let a = acc[3] * inv;
            let i = ((y * size + x) * 4) as usize;
            if a > 0.0 {
                out[i] = (acc[0] * inv / a).round().clamp(0.0, 255.0) as u8;
                out[i + 1] = (acc[1] * inv / a).round().clamp(0.0, 255.0) as u8;
                out[i + 2] = (acc[2] * inv / a).round().clamp(0.0, 255.0) as u8;
                out[i + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
