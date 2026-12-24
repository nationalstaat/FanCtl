//! Fond anime : GIF pixel-art embarque, decode en continu sur un thread dedie
//! et envoye image par image vers l'interface (une seule texture GPU mise a jour).

use eframe::egui::{
    pos2, vec2, Color32, ColorImage, Context, LayerId, Mesh, Painter, Rect, Shape, TextureHandle, TextureOptions,
};
use image::codecs::gif::GifDecoder;
use image::AnimationDecoder;
use std::io::Cursor;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::time::Duration;

const GIF_BYTES: &[u8] = include_bytes!("../assets/backdrop.gif");
const FRAME_DELAY_FALLBACK: Duration = Duration::from_millis(140);

struct Frame {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
    delay: Duration,
}

pub struct Backdrop {
    rx: Receiver<Frame>,
    tex: Option<TextureHandle>,
    img_size: [usize; 2],
    delay: Duration,
}

fn decode_loop(tx: SyncSender<Frame>) {
    loop {
        let Ok(decoder) = GifDecoder::new(Cursor::new(GIF_BYTES)) else {
            return;
        };
        for frame in decoder.into_frames() {
            let Ok(frame) = frame else {
                return;
            };
            let delay: Duration = frame.delay().into();
            let delay = if delay.is_zero() { FRAME_DELAY_FALLBACK } else { delay };
            let (width, height) = (frame.buffer().width() as usize, frame.buffer().height() as usize);
            let pixels = frame.into_buffer().into_raw();
            if tx.send(Frame { pixels, width, height, delay }).is_err() {
                return;
            }
            // Cadence reelle du GIF : 140 ms par image ici, la file ne sert que de tampon.
            std::thread::sleep(delay);
        }
    }
}

impl Backdrop {
    pub fn new() -> Self {
        let (tx, rx) = sync_channel(2);
        let _ = std::thread::Builder::new()
            .name("fanctl-backdrop".into())
            .spawn(move || decode_loop(tx));
        Backdrop {
            rx,
            tex: None,
            img_size: [0, 0],
            delay: Duration::from_millis(140),
        }
    }

    /// Recupere la derniere image decodee et met a jour la texture.
    pub fn update(&mut self, ctx: &Context) {
        let mut latest = None;
        while let Ok(frame) = self.rx.try_recv() {
            latest = Some(frame);
        }
        if let Some(frame) = latest {
            let image = ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.pixels);
            match &mut self.tex {
                Some(tex) => tex.set(image, TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("backdrop", image, TextureOptions::LINEAR)),
            }
            self.img_size = [frame.width, frame.height];
            self.delay = frame.delay;
        }
        ctx.request_repaint_after(self.delay);
    }

    /// Peint le GIF en couverture plein cadre puis les voiles sombres.
    pub fn paint(&self, ctx: &Context) {
        let rect = ctx.content_rect();
        let painter = ctx
            .layer_painter(LayerId::background())
            .with_clip_rect(rect);

        if let Some(tex) = &self.tex {
            let [iw, ih] = self.img_size;
            if iw > 0 && ih > 0 {
                let img_aspect = iw as f32 / ih as f32;
                let rect_aspect = rect.width() / rect.height().max(1.0);
                let dest = if rect_aspect > img_aspect {
                    let h = rect.width() / img_aspect;
                    Rect::from_center_size(rect.center(), vec2(rect.width(), h))
                } else {
                    let w = rect.height() * img_aspect;
                    Rect::from_center_size(rect.center(), vec2(w, rect.height()))
                };
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(tex.id(), dest, uv, Color32::WHITE);
            }
        }

        // Voile principal : le pixel-art reste lisible en ambiance, sans concurrencer l'interface.
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(72));
        painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(9, 12, 18, 50));

        // Degrades haut / bas pour ancrer la barre superieure et le bord inferieur.
        let top_h = (rect.height() * 0.24).max(80.0);
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + top_h));
        vgradient(&painter, top, Color32::from_black_alpha(150), Color32::from_black_alpha(0));

        let bot_h = (rect.height() * 0.28).max(90.0);
        let bot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - bot_h), rect.max);
        vgradient(&painter, bot, Color32::from_black_alpha(0), Color32::from_black_alpha(120));
    }
}

fn vgradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(Shape::mesh(mesh));
}
