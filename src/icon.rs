//! Symbole FanCtl, commun à la fenêtre, à la barre d'outils et aux ressources du build.
//! Une aube en courbes de Bézier, répétée six fois. Le vide central reste transparent.

type Point = [f32; 2];

fn vane() -> Vec<Point> {
    let mut path = vec![[-0.24, 0.045]];
    for [b, c, d] in [
        [[-0.245, -0.43], [-0.015, -0.825], [0.417, -0.86]],
        [[0.185, -0.991], [-0.17, -0.999], [-0.383, -0.88]],
        [[-0.61, -0.751], [-0.597, -0.245], [-0.24, 0.045]],
    ] {
        let a = *path.last().unwrap();
        for j in 1..=28 {
            let t = j as f32 / 28.0;
            let u = 1.0 - t;
            path.push(std::array::from_fn(|i| {
                u * u * u * a[i] + 3.0 * u * u * t * b[i] + 3.0 * u * t * t * c[i] + t * t * t * d[i]
            }));
        }
    }
    path
}

/// Rastérisation par lignes avec suréchantillonnage, y compris pour le format 16 px.
pub fn rgba(size: u32) -> Vec<u8> {
    let n = size as usize;
    let ss = if n <= 64 { 8 } else { 4 };
    let side = n * ss;
    let mut hits = vec![0u8; n * n];
    let path = vane();
    for blade in 0..6 {
        let (s, c) = (blade as f32 * std::f32::consts::TAU / 6.0).sin_cos();
        // Davantage d'espace entre les pales aux petites tailles.
        let k = if n <= 24 { 0.91 } else { 1.0 };
        let points: Vec<Point> = path
            .iter()
            .map(|&[x, y]| {
                let x = (x + 0.18) * k - 0.18;
                let y = (y + 0.63) * k - 0.63;
                [
                    (1.0 + x * c - y * s) * 0.5 * side as f32,
                    (1.0 + y * c + x * s) * 0.5 * side as f32,
                ]
            })
            .collect();
        let mut cuts = Vec::new();
        for row in 0..side {
            let y = row as f32 + 0.5;
            cuts.clear();
            for w in points.windows(2) {
                let ([x0, y0], [x1, y1]) = (w[0], w[1]);
                if (y0 > y) != (y1 > y) {
                    let x = x0 + (y - y0) * (x1 - x0) / (y1 - y0);
                    cuts.push(((x + 0.5) as usize).min(side));
                }
            }
            cuts.sort_unstable();
            for span in cuts.chunks_exact(2) {
                for col in span[0]..span[1] {
                    hits[row / ss * n + col / ss] += 1;
                }
            }
        }
    }
    let mut out = Vec::with_capacity(n * n * 4);
    for (i, count) in hits.into_iter().enumerate() {
        if count == 0 {
            out.extend_from_slice(&[0; 4]);
            continue;
        }
        let t = ((0.4 * (i % n) as f32 + 0.6 * (i / n) as f32) / n as f32 - 0.12).clamp(0.0, 0.82);
        out.extend_from_slice(&[
            (123.0 - t * 155.0) as u8,
            (255.0 - t * 75.0) as u8,
            (221.0 - t * 54.0) as u8,
            (255 * count as usize / (ss * ss)).min(255) as u8,
        ]);
    }
    out
}
