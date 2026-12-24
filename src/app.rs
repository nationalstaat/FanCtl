//! Interface egui : barre superieure en verre, panneau capteurs, cartes ventilateurs.

use crate::backdrop::Backdrop;
use crate::config::{Curve, Mode};
use crate::engine::{Engine, FanView, TempView, View};
use crate::ffi::{FB_STATUS_NEED_ADMIN, FB_STATUS_NEED_DRIVER, FB_STATUS_NO_SUPERIO};
use crate::theme::*;
use crate::widgets::{curve_editor, gauge, ghost_button, pill, primary_button, segmented, slider_pwm, sparkline};
use crate::platform;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Ui,
};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HIST_CAP: usize = 72;
const POLL_OPTIONS: [u64; 5] = [25, 50, 100, 250, 500];

pub struct App {
    engine: Engine,
    view: Arc<View>,
    backdrop: Backdrop,
    last_seq: u64,
    last_hist: Instant,
    temp_hist: HashMap<i32, VecDeque<f32>>,
    rpm_hist: HashMap<i32, VecDeque<f32>>,
    pwm_hist: HashMap<i32, VecDeque<f32>>,
    curves: HashMap<i32, Curve>,
    manual_draft: HashMap<i32, f32>,
    spin: HashMap<i32, f32>,
    known_fans: Vec<i32>,
    show_report: bool,
    driver_error: Option<String>,
}

fn mode_color(mode: Mode) -> Color32 {
    match mode {
        Mode::Auto => GREEN,
        Mode::Manual => AMBER,
        Mode::Curve => ACCENT,
    }
}

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Auto => "Auto",
        Mode::Manual => "Manuel",
        Mode::Curve => "Courbe",
    }
}

fn push_hist(map: &mut HashMap<i32, VecDeque<f32>>, id: i32, value: f32) {
    let dq = map.entry(id).or_default();
    if dq.len() >= HIST_CAP {
        dq.pop_front();
    }
    dq.push_back(value);
}

/// Vitesse de rotation visuelle de l'icone (rad/s) : arret a 0, ralenti vers 0,5 tr/s,
/// rapide vers 2,3 tr/s a pleine charge. Basee sur les tr/min reels, sinon sur la sortie PWM.
fn spin_omega(fan: &FanView) -> f32 {
    let basis = if fan.rpm >= 0.0 {
        (fan.rpm / 2400.0).clamp(0.0, 1.2)
    } else if let Some(p) = fan.output_pct {
        (p / 100.0).clamp(0.0, 1.2)
    } else {
        0.0
    };
    if basis <= 0.02 {
        0.0
    } else {
        (0.25 + 2.1 * basis.powf(1.1)) * std::f32::consts::TAU
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        crate::theme::install(&cc.egui_ctx);
        let engine = Engine::start();
        let view = engine.view();
        App {
            engine,
            view,
            backdrop: Backdrop::new(),
            last_seq: 0,
            last_hist: Instant::now() - Duration::from_secs(1),
            temp_hist: HashMap::new(),
            rpm_hist: HashMap::new(),
            pwm_hist: HashMap::new(),
            curves: HashMap::new(),
            manual_draft: HashMap::new(),
            spin: HashMap::new(),
            known_fans: Vec::new(),
            show_report: false,
            driver_error: None,
        }
    }

    fn restart_engine(&mut self) {
        self.engine = Engine::start();
        self.view = self.engine.view();
        self.last_seq = 0;
        self.last_hist = Instant::now() - Duration::from_secs(1);
        self.temp_hist.clear();
        self.rpm_hist.clear();
        self.pwm_hist.clear();
        self.curves.clear();
        self.manual_draft.clear();
        self.spin.clear();
        self.known_fans.clear();
    }

    fn ingest(&mut self, view: &View) {
        for f in &view.fans {
            if !self.curves.contains_key(&f.id) {
                self.curves.insert(f.id, f.curve.clone());
            }
            if !self.manual_draft.contains_key(&f.id) {
                self.manual_draft.insert(f.id, f.manual_pct);
            }
        }
        let new_ids: Vec<i32> = view.fans.iter().map(|f| f.id).collect();
        if new_ids != self.known_fans {
            self.known_fans = new_ids;
        }
        if self.last_hist.elapsed() < Duration::from_millis(220) {
            return;
        }
        self.last_hist = Instant::now();
        for t in &view.temps {
            if t.celsius.is_finite() && t.celsius > 0.0 {
                push_hist(&mut self.temp_hist, t.id, t.celsius);
            }
        }
        for f in &view.fans {
            if f.rpm.is_finite() && f.rpm >= 0.0 {
                push_hist(&mut self.rpm_hist, f.id, f.rpm);
            }
            if let Some(p) = f.output_pct {
                push_hist(&mut self.pwm_hist, f.id, p);
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, view: &View) {
        let rect = ui.max_rect();
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BORDER));
        ui.horizontal_centered(|ui| {
            // Bloc marque : simple wordmark, sans vignette.
            ui.label(RichText::new("FanCtl").font(display(17.5)).color(TEXT));
            ui.add_space(16.0);
            vsep(ui, 18.0);
            ui.add_space(16.0);

            // Grappe d'etat unique : backend, elevation, cycle de scrutation.
            let backend_dot = if view.backend == 0 { AMBER } else { GREEN };
            let admin_label = platform::admin_label(view.admin);
            let admin_dot = if view.admin { GREEN } else { AMBER };
            let cycle = if view.poll_us > 0 {
                format!("Cycle {} µs", view.poll_us)
            } else {
                "Cycle —".to_string()
            };
            status_cluster(
                ui,
                &[
                    (view.backend_label(), Some(backend_dot)),
                    (admin_label, Some(admin_dot)),
                    (cycle.as_str(), None),
                ],
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Rapport", ACCENT) {
                    self.show_report = !self.show_report;
                }
                ui.add_space(12.0);
                vsep(ui, 18.0);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("{} ventilateurs · {} capteurs", view.fans.len(), view.temps.len()))
                        .font(text(12.0))
                        .color(MUTED),
                );
            });
        });
    }

    fn side_panel(&mut self, ui: &mut Ui, view: &View, ctx: &egui::Context) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            section(ui, "Capteurs");
            if view.temps.is_empty() {
                ui.label(RichText::new("Aucun capteur détecté.").font(text(12.5)).color(MUTED));
            }
            let hottest = view
                .temps
                .iter()
                .filter(|t| t.celsius > 0.0 && t.celsius < 130.0)
                .map(|t| t.celsius)
                .fold(f32::NEG_INFINITY, f32::max);
            let row_w = ui.available_width();
            ui.spacing_mut().item_spacing.y = 3.0;
            for t in &view.temps {
                let valid = t.celsius.is_finite() && t.celsius > -50.0;
                let col = if t.celsius > 0.0 { temp_color(t.celsius) } else { FAINT };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 22.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.2, col);
                    let is_hot = (t.celsius - hottest).abs() < 0.01 && t.celsius > 0.0;
                    ui.allocate_ui_with_layout(
                        vec2((row_w - 112.0).max(60.0), 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let font = if is_hot { display(12.8) } else { text(12.8) };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&t.name).font(font).color(if is_hot { TEXT } else { MUTED }),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let txt = if valid {
                            format!("{:.1} °C", t.celsius).replace('.', ",")
                        } else {
                            "—".to_string()
                        };
                        ui.label(RichText::new(txt).font(mono(12.5)).color(col));
                    });
                });
            }
            ui.spacing_mut().item_spacing.y = 8.0;

            divider(ui);

            section(ui, "Acquisition");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Intervalle de lecture").font(text(12.0)).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} ms", view.poll_ms)).font(mono(12.0)).color(TEXT));
                });
            });
            let labels = ["25", "50", "100", "250", "500"];
            let mut sel = 2usize;
            let mut best = f32::INFINITY;
            for (i, ms) in POLL_OPTIONS.iter().enumerate() {
                let d = ((*ms as f32) - view.poll_ms as f32).abs();
                if d < best {
                    best = d;
                    sel = i;
                }
            }
            if let Some(i) = segmented(ui, &labels, sel) {
                self.engine.set_poll_ms(POLL_OPTIONS[i]);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Tout en auto", ACCENT) {
                    self.engine.all_auto();
                }
                if ghost_button(ui, "Rapport", ACCENT) {
                    self.show_report = !self.show_report;
                }
            });

            divider(ui);

            section(ui, "Périphériques");
            if view.chips.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("Simulation interne : 4 ventilateurs virtuels, 4 capteurs.")
                            .font(text(12.0))
                            .color(MUTED),
                    )
                    .wrap(),
                );
            } else {
                for c in &view.chips {
                    ui.label(RichText::new(c).font(mono(11.5)).color(MUTED));
                }
            }
            if view.backend == 0 {
                ui.add_space(6.0);
                let msg = match view.status {
                    FB_STATUS_NEED_ADMIN => platform::msg_need_admin(),
                    FB_STATUS_NEED_DRIVER => platform::msg_need_driver(),
                    FB_STATUS_NO_SUPERIO => platform::msg_no_superio(),
                    _ => platform::msg_fallback(),
                };
                let warn_fg = Color32::from_rgb(228, 192, 140);
                Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(214, 162, 96, 20))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(214, 162, 96, 62)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        let w = ui.available_width();
                        ui.set_width(w);
                        ui.set_max_width(w);
                        ui.add(
                            egui::Label::new(RichText::new(msg).font(text(11.8)).color(warn_fg)).wrap(),
                        );
                        if view.status == FB_STATUS_NEED_ADMIN || view.status == FB_STATUS_NEED_DRIVER {
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| self.fix_buttons(ui, view, ctx));
                        }
                        if let Some(err) = &self.driver_error {
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(RichText::new(err).font(text(11.2)).color(RED)).wrap());
                        }
                    });
            }

            divider(ui);
            ui.label(
                RichText::new(format!("{} : {}", platform::driver_label(), view.driver))
                    .font(text(11.5))
                    .color(FAINT),
            );
            ui.label(
                RichText::new("Écriture PWM directe · aucun verrou côté interface")
                    .font(text(11.5))
                    .color(FAINT),
            );
        });
    }

    /// Actions de correction proposees dans le bandeau ambre selon la plateforme.
    fn fix_buttons(&mut self, ui: &mut Ui, view: &View, ctx: &egui::Context) {
        match view.status {
            FB_STATUS_NEED_ADMIN => {
                #[cfg(target_os = "windows")]
                {
                    if ghost_button(ui, "Relancer en administrateur", AMBER)
                        && platform::relaunch_elevated()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    if ghost_button(ui, "Autoriser l'accès PWM", AMBER) {
                        match platform::install_udev_rule() {
                            Ok(()) => {
                                self.driver_error = None;
                                self.restart_engine();
                                ctx.request_repaint();
                            }
                            Err(e) => self.driver_error = Some(e),
                        }
                    }
                }
            }
            FB_STATUS_NEED_DRIVER => {
                #[cfg(target_os = "windows")]
                {
                    if ghost_button(ui, "Installer PawnIO", AMBER) {
                        self.driver_error = None;
                        match platform::install_pawnio() {
                            Ok(()) => {
                                self.restart_engine();
                                ctx.request_repaint();
                            }
                            Err(e) => self.driver_error = Some(e),
                        }
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    if ghost_button(ui, "Réanalyser", AMBER) {
                        self.driver_error = None;
                        self.restart_engine();
                        ctx.request_repaint();
                    }
                }
            }
            _ => {}
        }
    }

    fn fan_card(&mut self, ui: &mut Ui, fan: &FanView, temps: &[TempView], card_w: f32, min_h: f32) {
        let accent = mode_color(fan.mode);
        let inner_w = (card_w - 36.0).max(200.0);
        let frame = Frame::NONE
            .fill(GLASS_CARD)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(18))
            .shadow(egui::epaint::Shadow {
                offset: [0, 10],
                blur: 28,
                spread: 0,
                color: Color32::from_black_alpha(72),
            });

        frame.show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_min_height(min_h);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);

            // En-tete de carte
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(&fan.name).font(display(16.0)).color(TEXT));
                    let sub = if fan.chip.is_empty() {
                        "Ventilateur".to_string()
                    } else {
                        format!("{} · {}", fan.chip, fan.key.split('/').next_back().unwrap_or(""))
                    };
                    ui.label(RichText::new(sub).font(text(11.0)).color(FAINT));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !fan.controllable {
                        pill(ui, "Lecture seule", Some(FAINT), MUTED, SURFACE_1, BORDER);
                    } else {
                        let badge = format!("{} · {} %", mode_label(fan.mode), fan.output_pct.unwrap_or(0.0).round() as i32);
                        pill(ui, &badge, Some(accent), TEXT, SURFACE_1, BORDER);
                    }
                });
            });

            // Jauge + vitesse
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (pct, big, sub) = match fan.output_pct {
                    Some(p) => (Some(p), format!("{:.0}", p.round()), "%"),
                    None => (None, "AUTO".to_string(), ""),
                };
                // Phase d'animation continue : la vitesse change sans a-coup de rotation.
                let spin_angle = {
                    let dt = ui.input(|i| i.stable_dt).min(0.1);
                    let phase = self.spin.entry(fan.id).or_insert(0.0);
                    *phase = (*phase + spin_omega(fan) * dt) % std::f32::consts::TAU;
                    *phase
                };
                gauge(ui, 134.0, pct, &big, sub, accent, spin_angle);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(4.0);
                    ui.label(RichText::new("Vitesse").font(text(11.0)).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let rpm_txt = if fan.rpm >= 0.0 { format!("{:.0}", fan.rpm) } else { "—".to_string() };
                        ui.label(RichText::new(rpm_txt).font(display(27.0)).color(TEXT));
                        ui.label(RichText::new("tr/min").font(text(11.5)).color(MUTED));
                    });
                    let hist = self.rpm_hist.get(&fan.id);
                    let sw = (inner_w - 134.0 - 14.0).max(80.0);
                    if let Some(dq) = hist {
                        sparkline(ui, vec2(sw, 32.0), dq, accent);
                    } else {
                        ui.add_space(32.0);
                    }
                    ui.add_space(4.0);
                    let pwm_lu = match fan.hw_pwm {
                        Some(p) => format!("PWM lu : {:.0} %", p.round()),
                        None => "PWM lu : —".to_string(),
                    };
                    ui.label(RichText::new(pwm_lu).font(mono(11.5)).color(MUTED));
                    if let Some(t) = fan.curve_temp_c {
                        ui.label(
                            RichText::new(format!("T° courbe : {:.1} °C", t).replace('.', ","))
                                .font(mono(11.5))
                                .color(ACCENT),
                        );
                    } else if fan.rpm < 0.0 && fan.controllable {
                        ui.label(RichText::new("Tachymètre : —").font(mono(11.5)).color(FAINT));
                    }
                });
            });

            if !fan.controllable {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(platform::readonly_hint()).font(text(12.2)).color(MUTED),
                    )
                    .wrap(),
                );
                if let Some(err) = &fan.error {
                    ui.label(RichText::new(err).font(text(11.8)).color(RED));
                }
                return;
            }

            ui.add_space(2.0);
            let sel = match fan.mode {
                Mode::Auto => 0,
                Mode::Manual => 1,
                Mode::Curve => 2,
            };
            if let Some(i) = segmented(ui, &["Auto", "Manuel", "Courbe"], sel) {
                let new_mode = match i {
                    0 => Mode::Auto,
                    1 => Mode::Manual,
                    _ => Mode::Curve,
                };
                if new_mode == Mode::Manual {
                    self.manual_draft.insert(fan.id, fan.manual_pct);
                }
                self.engine.set_mode(fan.id, new_mode);
            }

            match fan.mode {
                Mode::Auto => {
                    ui.add(
                        egui::Label::new(
                            RichText::new("Régulation matérielle d'origine (BIOS / contrôleur embarqué).")
                                .font(text(12.2))
                                .color(MUTED),
                        )
                        .wrap(),
                    );
                }
                Mode::Manual => {
                    let mut val = *self.manual_draft.get(&fan.id).unwrap_or(&fan.manual_pct);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Consigne manuelle").font(text(11.5)).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.0} %", val)).font(mono(13.0)).color(AMBER));
                        });
                    });
                    if slider_pwm(ui, &mut val, AMBER) {
                        self.manual_draft.insert(fan.id, val);
                        self.engine.set_manual(fan.id, val);
                    }
                }
                Mode::Curve => {
                    let curve = self.curves.entry(fan.id).or_insert_with(|| fan.curve.clone());
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Source").font(text(11.5)).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut chosen = curve.temp.clone();
                            let valid: Vec<&TempView> = temps
                                .iter()
                                .filter(|t| t.celsius.is_finite() && t.celsius > 0.0 && t.celsius < 130.0)
                                .collect();
                            egui::ComboBox::from_id_salt(("curve_src", fan.id))
                                .selected_text(RichText::new(if chosen.is_empty() { "Automatique" } else { chosen.as_str() }).font(text(12.2)).color(TEXT))
                                .width(190.0)
                                .show_ui(ui, |ui| {
                                    for t in &valid {
                                        ui.selectable_value(&mut chosen, t.name.clone(), t.name.as_str());
                                    }
                                });
                            if chosen != curve.temp && !chosen.is_empty() {
                                curve.temp = chosen;
                                changed = true;
                            }
                        });
                    });
                    let live = fan.curve_temp_c;
                    if curve_editor(ui, curve, live, ACCENT) {
                        changed = true;
                    }
                    if changed {
                        curve.sanitize();
                        self.engine.set_curve(fan.id, curve.clone());
                    }
                    let info = match live {
                        Some(t) => format!("{:.1} °C → {:.0} %", t, curve.eval(t)).replace('.', ","),
                        None => "Capteur indisponible : maintien de la dernière consigne.".to_string(),
                    };
                    ui.label(RichText::new(info).font(mono(11.5)).color(MUTED));
                }
            }

            if let Some(err) = &fan.error {
                ui.label(RichText::new(err).font(text(11.8)).color(RED));
            }
        });
    }

    fn central(&mut self, ui: &mut Ui, view: &View) {
        let fans = view.fans.clone();
        let temps = view.temps.clone();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ventilateurs").font(display(14.0)).color(TEXT));
                ui.label(
                    RichText::new(format!("· {}", fans.len()))
                        .font(text(13.0))
                        .color(FAINT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("PWM direct · courbes déplaçables").font(text(11.5)).color(FAINT));
                });
            });
            ui.add_space(6.0);

            if !view.connected {
                Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(220, 114, 114, 24))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(220, 114, 114, 78)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(platform::msg_unreachable())
                                .font(text(12.2))
                                .color(RED),
                        );
                    });
                ui.add_space(8.0);
            }

            if fans.is_empty() {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Aucun ventilateur détecté").font(display(20.0)).color(MUTED));
                    ui.label(
                        RichText::new(platform::msg_empty_fans()).font(text(12.5)).color(FAINT),
                    );
                });
                return;
            }

            let spacing = 16.0;
            let avail = ui.available_width();
            let cols = if avail >= 720.0 { 2 } else { 1 };
            let card_w = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).floor();

            for row in fans.chunks(cols) {
                // Aligne la hauteur des cartes d'une meme rangee sur la plus haute.
                let row_min_h = if row.iter().any(|f| f.controllable && f.mode == Mode::Curve) { 408.0 } else { 286.0 };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    for fan in row {
                        ui.allocate_ui_with_layout(
                            vec2(card_w, 10.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.push_id(fan.id, |ui| {
                                    self.fan_card(ui, fan, &temps, card_w, row_min_h);
                                });
                            },
                        );
                    }
                });
                ui.add_space(spacing);
            }
            ui.add_space(4.0);
        });
    }

    fn report_window(&mut self, ctx: &egui::Context, view: &View) {
        if !self.show_report {
            return;
        }
        let mut open = true;
        egui::Window::new("Rapport d'identification matérielle")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(460.0).auto_shrink([false, false]).show(ui, |ui| {
                    let text = if view.report.is_empty() { "(rapport vide)" } else { view.report.as_str() };
                    ui.add(
                        egui::Label::new(RichText::new(text).font(mono(11.5)).color(TEXT))
                            .selectable(true)
                            .wrap(),
                    );
                });
            });
        self.show_report = open;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let view = self.engine.view();
        if view.seq != self.last_seq {
            self.last_seq = view.seq;
        }
        self.ingest(&view);
        self.view = view;
        let view = self.view.clone();

        self.backdrop.update(&ctx);
        self.backdrop.paint(&ctx);

        egui::Panel::top("header")
            .exact_size(60.0)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(GLASS_HEADER).inner_margin(Margin::symmetric(22, 0)))
            .show(ui, |ui| self.header(ui, &view));

        egui::Panel::right("side")
            .resizable(false)
            .exact_size(312.0)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(GLASS_SIDE).inner_margin(Margin::symmetric(18, 16)))
            .show(ui, |ui| self.side_panel(ui, &view, &ctx));

        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(20, 16)))
            .show(ui, |ui| self.central(ui, &view));

        self.report_window(&ctx, &view);

        // Animation de l'icone ventilateur : rafraichissement a ~60 Hz.
        if view.fans.is_empty() {
            let wait = view.poll_ms.clamp(16, 100);
            ctx.request_repaint_after(Duration::from_millis(wait));
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

/// Separateur vertical fin, centre sur la ligne courante.
fn vsep(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), Stroke::new(1.0, BORDER_HI.gamma_multiply(0.7)));
}

/// Grappe d'etats dans une capsule unique : pastille coloree optionnelle + texte, separateurs fins.
fn status_cluster(ui: &mut Ui, items: &[(&str, Option<Color32>)]) {
    let font = text(12.0);
    let fg = Color32::from_rgb(204, 211, 222);
    let p = ui.painter();
    let galleys: Vec<_> = items
        .iter()
        .map(|(label, _)| p.layout_no_wrap((*label).to_owned(), font.clone(), fg))
        .collect();
    let h = 28.0;
    let pad = 12.0;
    let dot_w = 12.0;
    let sep_w = 19.0;
    let mut w = pad * 2.0;
    for (i, (_, dot)) in items.iter().enumerate() {
        w += galleys[i].size().x + if dot.is_some() { dot_w } else { 0.0 };
        if i + 1 < items.len() {
            w += sep_w;
        }
    }
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), SURFACE_1);
    p.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let cy = rect.center().y;
    let mut x = rect.left() + pad;
    for (i, (label, dot)) in items.iter().enumerate() {
        if let Some(dc) = dot {
            p.circle_filled(pos2(x + 3.5, cy), 3.0, *dc);
            x += dot_w;
        }
        p.text(pos2(x, cy), Align2::LEFT_CENTER, *label, font.clone(), fg);
        x += galleys[i].size().x;
        if i + 1 < items.len() {
            let sx = x + 9.0;
            p.line_segment([pos2(sx, cy - 7.0), pos2(sx, cy + 7.0)], Stroke::new(1.0, BORDER));
            x += sep_w;
        }
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(title).font(display(13.0)).color(TEXT));
    ui.add_space(2.0);
}

fn divider(ui: &mut Ui) {
    ui.add_space(10.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, BORDER));
    ui.add_space(10.0);
}
