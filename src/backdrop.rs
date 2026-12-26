//! Fond animé indépendant de la configuration matérielle.
use crate::{config::Config, theme::*, widgets::ghost_button};
use eframe::egui::{self, Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions};
use image::{codecs::gif::GifDecoder, AnimationDecoder, ImageDecoder};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

const ORIGINAL: &[u8] = include_bytes!("../assets/backdrop.gif");
const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq)]
enum Source {
    #[default]
    Original,
    File(PathBuf),
    Off,
}

impl Source {
    fn path() -> PathBuf {
        Config::path().with_file_name("background.json")
    }

    fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)
    }
}

struct Frame {
    image: ColorImage,
    delay: Duration,
}

type Result<T> = std::result::Result<T, &'static str>;

// Un tampon borné assure la contre-pression. Fermer le canal arrête aussi le décodeur.
fn stream(bytes: &[u8], tx: &SyncSender<Result<Frame>>) -> Result<()> {
    loop {
        let mut decoder =
            GifDecoder::new(Cursor::new(bytes)).map_err(|_| "Ce fichier n’est pas un GIF valide.")?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(128 * 1024 * 1024);
        decoder
            .set_limits(limits)
            .map_err(|_| "GIF trop grand (4 096 px maximum par côté).")?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || w * h > 8_388_608 {
            return Err("Dimensions du GIF non prises en charge.");
        }
        let mut count = 0;
        for frame in decoder.into_frames() {
            let frame = frame.map_err(|_| "Impossible de décoder ce GIF.")?;
            let delay = Duration::from(frame.delay()).max(Duration::from_millis(20));
            let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], frame.buffer().as_raw());
            if tx.send(Ok(Frame { image, delay })).is_err() {
                return Ok(());
            }
            count += 1;
        }
        match count {
            0 => return Err("Le GIF ne contient aucune image."),
            1 => return Ok(()),
            _ => {}
        }
    }
}

fn decode(source: Source, tx: &SyncSender<Result<Frame>>) -> Result<()> {
    match source {
        Source::Off => Ok(()),
        Source::Original => stream(ORIGINAL, tx),
        Source::File(path) => {
            let file = std::fs::File::open(path).map_err(|_| "GIF introuvable ou inaccessible.")?;
            let mut bytes = Vec::new();
            file.take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "Lecture du GIF impossible.")?;
            if bytes.len() as u64 > MAX_BYTES {
                return Err("Choisis un GIF de 64 Mo maximum.");
            }
            stream(&bytes, tx)
        }
    }
}

pub struct Backdrop {
    pub open: bool,
    active: Source,
    pending: Option<Source>,
    frames: Option<Receiver<Result<Frame>>>,
    texture: Option<TextureHandle>,
    due: Instant,
    error: Option<&'static str>,
    picker: Option<Receiver<Result<Option<PathBuf>>>>,
}

impl Backdrop {
    pub fn new() -> Self {
        let source = std::fs::read(Source::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut bg = Self {
            open: false,
            active: Source::Off,
            pending: None,
            frames: None,
            texture: None,
            due: Instant::now(),
            error: None,
            picker: None,
        };
        bg.select(source, false);
        bg
    }

    fn select(&mut self, source: Source, persist: bool) {
        self.error = None;
        self.frames = None;
        self.pending = None;
        if source == Source::Off {
            self.texture = None;
            self.activate(source, persist);
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.due = Instant::now();
        if persist {
            self.pending = Some(source.clone());
        } else {
            self.active = source.clone();
        }
        self.frames = Some(rx);
        std::thread::spawn(move || {
            if let Err(e) = decode(source, &tx) {
                let _ = tx.send(Err(e));
            }
        });
    }

    fn activate(&mut self, source: Source, persist: bool) {
        self.active = source;
        if persist && self.active.save().is_err() {
            self.warn("Impossible de mémoriser le choix du fond.");
        }
    }

    fn warn(&mut self, msg: &'static str) {
        self.error = Some(msg);
        self.open = true;
    }

    fn update(&mut self, ctx: &Context) {
        if let Some(rx) = &self.picker {
            match rx.try_recv() {
                Ok(choice) => {
                    self.picker = None;
                    match choice {
                        Ok(Some(path)) => self.select(Source::File(path), true),
                        Ok(None) => {}
                        Err(e) => self.warn(e),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.picker = None,
                Err(_) => {}
            }
        }
        let Some(rx) = &self.frames else { return };
        if Instant::now() >= self.due {
            match rx.try_recv() {
                Ok(Ok(frame)) => {
                    if let Some(tex) = &mut self.texture {
                        tex.set(frame.image, TextureOptions::LINEAR);
                    } else {
                        self.texture = Some(ctx.load_texture("backdrop", frame.image, TextureOptions::LINEAR));
                    }
                    self.due = Instant::now() + frame.delay;
                    if let Some(source) = self.pending.take() {
                        self.activate(source, true);
                    }
                }
                Ok(Err(msg)) => {
                    if self.pending.is_some() {
                        self.select(self.active.clone(), false);
                    } else if self.active != Source::Original {
                        self.select(Source::Original, true);
                    } else {
                        self.frames = None;
                    }
                    self.warn(msg);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.frames = None,
                Err(_) => {}
            }
        }
        if self.frames.is_some() {
            ctx.request_repaint_after(
                self.due
                    .saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(12)),
            );
        }
    }

    pub fn surface(&self, color: Color32, alpha: u8) -> Color32 {
        if self.texture.is_some() {
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
        } else {
            color
        }
    }

    pub fn paint(&mut self, ui: &egui::Ui) {
        self.update(ui.ctx());
        let rect = ui.max_rect();
        let p = ui.painter();
        p.rect_filled(rect, 0, BG);
        if let Some(tex) = &self.texture {
            let size = tex.resolution_vec2();
            let scale = (rect.width() / size.x).max(rect.height() / size.y);
            let dest = Rect::from_center_size(rect.center(), size * scale);
            p.image(
                tex.id(),
                dest,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            p.rect_filled(rect, 0, Color32::from_rgba_unmultiplied(6, 10, 16, 112));
        }
    }

    pub fn window(&mut self, ctx: &Context) {
        let mut open = self.open;
        egui::Window::new("Fond d’écran")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width(362.0);
                let label = match &self.active {
                    Source::Original => "GIF d’origine".into(),
                    Source::Off => "Fond uni".into(),
                    Source::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                };
                ui.add(egui::Label::new(egui::RichText::new(label).color(ACCENT)).truncate());
                if let Some(tex) = &self.texture {
                    ui.add(
                        egui::Image::new(tex)
                            .fit_to_exact_size(egui::vec2(362., 146.))
                            .maintain_aspect_ratio(true)
                            .corner_radius(8),
                    );
                }
                if let Some(msg) = self.error {
                    ui.colored_label(AMBER, msg);
                }
                if self.pending.is_some() {
                    ui.label("Chargement…");
                }
                if self.picker.is_none() {
                    ui.horizontal(|ui| {
                        if ghost_button(ui, "Changer le GIF", ACCENT) {
                            let (tx, rx) = mpsc::channel();
                            self.picker = Some(rx);
                            let ctx = ctx.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(pick());
                                ctx.request_repaint();
                            });
                        }
                        if ghost_button(ui, "Enlever", ACCENT) {
                            self.select(Source::Off, true);
                        }
                        if ghost_button(ui, "Restaurer", ACCENT) {
                            self.select(Source::Original, true);
                        }
                    });
                } else {
                    ui.label("Sélection du fichier…");
                }
            });
        self.open = open;
    }
}

#[cfg(windows)]
fn pick() -> Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let filter: Vec<_> = "GIF (*.gif)\0*.gif\0\0".encode_utf16().collect();
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // Les deux tampons restent vivants pendant l'appel synchrone.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(None)
        } else {
            Err("Sélection du fichier impossible.")
        };
    }
    let len = buffer.iter().position(|&x| x == 0).unwrap_or(buffer.len());
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..len]).into()))
}

#[cfg(target_os = "linux")]
fn pick() -> Result<Option<PathBuf>> {
    for (cmd, args) in [
        ("zenity", vec!["--file-selection", "--file-filter=*.gif *.GIF"]),
        ("kdialog", vec!["--getopenfilename", ".", "*.gif *.GIF"]),
    ] {
        if let Ok(result) = std::process::Command::new(cmd).args(args).output() {
            if !result.status.success() {
                return Ok(None);
            }
            return Ok(Some(String::from_utf8_lossy(&result.stdout).trim_end().into()));
        }
    }
    Err("Installe Zenity ou KDialog pour choisir un GIF.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_animates_and_stops_when_disconnected() {
        let (tx, rx) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || decode(Source::Original, &tx));
        let next = || rx.recv_timeout(Duration::from_secs(8)).unwrap().unwrap();
        let first = next();
        let second = next();
        assert_eq!(first.image.width(), second.image.width());
        assert_ne!(first.image.pixels(), second.image.pixels());
        drop(rx);
        worker.join().unwrap().unwrap();
    }

    #[test]
    fn invalid_gif_is_rejected_without_a_frame() {
        let (tx, rx) = mpsc::sync_channel(1);
        assert!(stream(b"invalid", &tx).is_err());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn preferences_round_trip() {
        for source in [Source::Original, Source::Off, Source::File("été en ville.gif".into())] {
            let bytes = serde_json::to_vec(&source).unwrap();
            assert_eq!(serde_json::from_slice::<Source>(&bytes).unwrap(), source);
        }
    }
}
