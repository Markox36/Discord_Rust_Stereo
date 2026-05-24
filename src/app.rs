use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use egui::{
    Color32, FontFamily, FontId, Frame, Margin, Rounding, RichText, Stroke, Vec2,
};

use crate::backup::last_patch_caption;
use crate::discord::{quick_hub_badge_text, resolve_target, Target};
use crate::logger::{LogEntry, LogLevel, Logger};
use crate::platform::{hub_data_dir, log_path, platform_label, readable_os};

const APP_VERSION: &str = "1.2";

// ── Palette ──────────────────────────────────────────────────────────────────
const BG: Color32        = Color32::from_rgb(0x0b, 0x0c, 0x10);
const BG_CARD: Color32   = Color32::from_rgb(0x16, 0x17, 0x1e);
const BG_INPUT: Color32  = Color32::from_rgb(0x0e, 0x0f, 0x14);
const BG_LOG: Color32    = Color32::from_rgb(0x0a, 0x0b, 0x0f);
const BORDER: Color32    = Color32::from_rgb(0x28, 0x2a, 0x38);
const FG: Color32        = Color32::from_rgb(0xdc, 0xdd, 0xe4);
const FG_DIM: Color32    = Color32::from_rgb(0x8e, 0x93, 0xa8);
const ACCENT: Color32    = Color32::from_rgb(0x57, 0x65, 0xf2);
const ACCENT_GLOW: Color32 = Color32::from_rgb(0x8f, 0x98, 0xfd);
const ACCENT_DARK: Color32 = Color32::from_rgb(0x3a, 0x45, 0xc4);
const GREEN: Color32     = Color32::from_rgb(0x23, 0xa5, 0x59);
const GREEN_DIM: Color32 = Color32::from_rgb(0x17, 0x6b, 0x3a);
const ORANGE: Color32    = Color32::from_rgb(0xe6, 0x89, 0x00);
const ORANGE_DIM: Color32 = Color32::from_rgb(0x8a, 0x52, 0x00);
const LOG_OK: Color32    = Color32::from_rgb(0x3b, 0xa5, 0x5d);
const LOG_WARN: Color32  = Color32::from_rgb(0xfa, 0xa6, 0x1a);
const LOG_ERR: Color32   = Color32::from_rgb(0xed, 0x43, 0x37);
const LOG_INFO: Color32  = Color32::from_rgb(0x7a, 0x83, 0xee);
const BTN_SURFACE: Color32 = Color32::from_rgb(0x23, 0x25, 0x30);

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

// ── Action ───────────────────────────────────────────────────────────────────
#[derive(Clone, Copy, PartialEq)]
enum Action { Patch, Revert }

// ── App state ────────────────────────────────────────────────────────────────
pub struct App {
    discord_root: String,
    logger: Logger,
    busy: bool,
    status: String,
    action_rx: Option<Receiver<Result<(), String>>>,
    last_action: Action,
    sparkle_idx: usize,
    tagline_idx: usize,
    tagline_tick: f64,
}

impl App {
    pub fn new() -> Self {
        let log_file = {
            let p = log_path();
            if let Some(par) = p.parent() { let _ = std::fs::create_dir_all(par); }
            Some(p)
        };
        let _ = std::fs::create_dir_all(hub_data_dir());
        let logger = Logger::new(log_file);
        let mut app = Self {
            discord_root: String::new(),
            logger,
            busy: false,
            status: "Ready when you are".to_string(),
            action_rx: None,
            last_action: Action::Patch,
            sparkle_idx: 0,
            tagline_idx: 0,
            tagline_tick: 0.0,
        };
        app.autodetect();
        app
    }

    fn autodetect(&mut self) {
        match resolve_target(None) {
            Ok(t) => {
                self.discord_root = t.discord_root.to_string_lossy().into_owned();
                self.logger.ok(&format!("Auto-detected: {}", t.voice_dir.display()));
                self.status = "Ready".to_string();
            }
            Err(e) => {
                self.discord_root.clear();
                self.logger.warn(&e);
                self.status = "Auto-detect failed — try Browse.".to_string();
            }
        }
    }

    fn get_target(&self) -> Result<Target, String> {
        let p = self.discord_root.trim();
        if p.is_empty() { resolve_target(None) }
        else { resolve_target(Some(&PathBuf::from(p))) }
    }

    fn spawn_action(&mut self, action: Action) {
        if self.busy { return; }
        let tgt = match self.get_target() {
            Ok(t) => t,
            Err(e) => { self.logger.fail(&e); self.status = "Cannot resolve Discord install.".into(); return; }
        };
        let name = match action { Action::Patch => "Patch", Action::Revert => "Revert" };
        self.busy = true;
        self.last_action = action;
        self.status = format!("Running {}…", name);
        self.logger.info(&format!("=== {} ===", name));
        self.logger.info(&format!("Root: {}", tgt.discord_root.display()));
        self.logger.info(&format!("Voice: {}", tgt.voice_dir.display()));

        let (tx, rx) = mpsc::channel();
        self.action_rx = Some(rx);
        let log = self.logger.clone();
        std::thread::spawn(move || {
            let r = match action {
                Action::Patch  => crate::patch::patch(&tgt, &log),
                Action::Revert => crate::patch::revert(&tgt, &log),
            };
            let _ = tx.send(r);
        });
    }

    fn poll(&mut self) {
        let result = match &self.action_rx {
            Some(rx) => rx.try_recv().ok(),
            None => return,
        };
        if let Some(result) = result {
            self.action_rx = None;
            self.busy = false;
            let name = match self.last_action { Action::Patch => "Patch", Action::Revert => "Revert" };
            match result {
                Ok(()) => { self.status = format!("✓ {} complete.", name); }
                Err(e) => { self.logger.fail(&e); self.status = format!("{} failed.", name); }
            }
        }
    }
}

// ── egui App impl ─────────────────────────────────────────────────────────────
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();

        let t = ctx.input(|i| i.time);
        if t - self.tagline_tick > 4.5 {
            self.tagline_tick = t;
            self.tagline_idx = (self.tagline_idx + 1) % 3;
        }
        self.sparkle_idx = ((t * 3.0) as usize) % 4;

        ctx.request_repaint_after(std::time::Duration::from_millis(
            if self.busy { 50 } else { 80 },
        ));

        // ── Global style ──────────────────────────────────────────────────────
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = BG_CARD;
        style.visuals.override_text_color = Some(FG);
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.4);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        style.visuals.widgets.inactive.rounding = Rounding::same(6.0);
        style.visuals.widgets.hovered.rounding  = Rounding::same(6.0);
        style.visuals.widgets.active.rounding   = Rounding::same(6.0);
        style.spacing.item_spacing  = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(14.0, 8.0);
        ctx.set_style(style);

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG))
            .show(ctx, |ui| {
                // Stripe
                let ph = ((t * 1.1).sin() * 0.5 + 0.5) as f32;
                let stripe_c = lerp(ACCENT_DARK, ACCENT_GLOW, ph);
                let full_w = ui.available_width();
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(ui.min_rect().min, Vec2::new(full_w, 4.0)),
                    0.0, stripe_c,
                );
                ui.add_space(4.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    Frame::none()
                        .inner_margin(Margin::symmetric(24.0, 16.0))
                        .show(ui, |ui| {
                            self.hero(ui, t);
                            ui.add_space(20.0);
                            self.card(ui, t);
                        });
                });
            });
    }
}

// ── Panels ────────────────────────────────────────────────────────────────────
impl App {
    fn hero(&mut self, ui: &mut egui::Ui, _t: f64) {
        let sparkles = ["✦", "✧", "⋆", "✦"];
        let taglines = [
            "Patch stereo voice in one click — revert just as fast.",
            "Your original files are backed up before anything changes.",
            "No terminal. No config files. Just the buttons.",
        ];

        ui.horizontal(|ui| {
            ui.label(RichText::new(sparkles[self.sparkle_idx]).size(20.0).color(ACCENT_GLOW));
            ui.add_space(4.0);
            ui.label(
                RichText::new("Discord Stereo Hub")
                    .font(FontId::new(26.0, FontFamily::Proportional))
                    .strong()
                    .color(FG),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let badge_txt = quick_hub_badge_text(&self.discord_root);
                let badge_bg  = if badge_txt == "--" { BTN_SURFACE } else { ACCENT_DARK };
                Frame::none()
                    .fill(badge_bg)
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::symmetric(10.0, 4.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&badge_txt).size(11.0).strong().color(
                                if badge_txt == "--" { FG_DIM } else { Color32::WHITE },
                            ),
                        );
                    });
                ui.add_space(6.0);
                ui.label(RichText::new("detected:").size(10.0).color(FG_DIM));
            });
        });

        ui.add_space(6.0);
        ui.label(RichText::new(taglines[self.tagline_idx]).size(12.0).color(ACCENT_GLOW));
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("{} · {}", platform_label(), readable_os()))
                .size(10.0).color(FG_DIM),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("Stereo Hub v{}", APP_VERSION))
                .size(10.0).color(FG_DIM),
        );
    }

    fn card(&mut self, ui: &mut egui::Ui, t: f64) {
        Frame::none()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::same(20.0))
            .shadow(egui::epaint::Shadow {
                color: Color32::from_black_alpha(80),
                offset: Vec2::new(0.0, 4.0),
                blur: 16.0,
                spread: 0.0,
            })
            .show(ui, |ui| {
                self.install_section(ui);
                ui.add_space(16.0);
                separator(ui);
                ui.add_space(14.0);
                self.action_section(ui, t);
                ui.add_space(14.0);
                separator(ui);
                ui.add_space(12.0);
                self.log_section(ui, t);
            });
    }

    fn install_section(&mut self, ui: &mut egui::Ui) {
        section_label(ui, "Discord Installation");
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            // Path input
            let te = egui::TextEdit::singleline(&mut self.discord_root)
                .desired_width(f32::INFINITY)
                .hint_text("Discord install folder…")
                .font(FontId::new(12.0, FontFamily::Monospace))
                .margin(Margin::symmetric(10.0, 8.0));

            Frame::none()
                .fill(BG_INPUT)
                .stroke(Stroke::new(1.0, BORDER))
                .rounding(Rounding::same(8.0))
                .show(ui, |ui| {
                    ui.add(te);
                });
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ghost_btn(ui, "⟳  Auto-detect", !self.busy).clicked() {
                self.autodetect();
            }
            if ghost_btn(ui, "📁  Browse…", !self.busy).clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.discord_root = p.to_string_lossy().into_owned();
                    self.logger.info(&format!("Selected: {}", self.discord_root));
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let caption = last_patch_caption(&self.discord_root);
                ui.label(RichText::new(&caption).size(10.0).color(FG_DIM));
            });
        });
    }

    fn action_section(&mut self, ui: &mut egui::Ui, t: f64) {
        section_label(ui, "Actions");
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            // Patch button
            let patch_fill = if self.busy { GREEN_DIM } else { GREEN };
            let patch_hover = lerp(GREEN, Color32::from_rgb(0x2d, 0xc9, 0x6d), 0.4);
            let pr = colored_btn(ui, "▶  Patch", patch_fill, !self.busy, Vec2::new(150.0, 40.0));
            if pr.hovered() && !self.busy {
                ui.painter().rect_filled(pr.rect, Rounding::same(8.0), patch_hover.gamma_multiply(0.15));
            }
            if pr.clicked() { self.spawn_action(Action::Patch); }

            ui.add_space(10.0);

            // Revert button
            let rev_fill = if self.busy { ORANGE_DIM } else { ORANGE };
            let rev_hover = lerp(ORANGE, Color32::from_rgb(0xff, 0xb7, 0x40), 0.4);
            let rr = colored_btn(ui, "↩  Revert", rev_fill, !self.busy, Vec2::new(130.0, 40.0));
            if rr.hovered() && !self.busy {
                ui.painter().rect_filled(rr.rect, Rounding::same(8.0), rev_hover.gamma_multiply(0.15));
            }
            if rr.clicked() { self.spawn_action(Action::Revert); }

            ui.add_space(12.0);

            // Status
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| {
                let ph = ((t * 0.8).sin() * 0.5 + 0.5) as f32;
                let sc = if self.status.starts_with('✓') {
                    lerp(LOG_OK, Color32::WHITE, ph * 0.3)
                } else if self.status.starts_with("Ready") {
                    lerp(FG_DIM, ACCENT_GLOW, ph * 0.4)
                } else if self.busy {
                    lerp(ACCENT, ACCENT_GLOW, ph)
                } else {
                    FG_DIM
                };
                ui.label(RichText::new(&self.status).size(11.0).color(sc));
            });
        });

        if self.busy {
            ui.add_space(8.0);
            let ph = ((t * 2.5).sin() * 0.5 + 0.5) as f32;
            let bar_w = ui.available_width();
            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 3.0), egui::Sense::hover());
            ui.painter().rect_filled(bar_rect, Rounding::same(2.0), BORDER);
            let fill_w = bar_w * (0.2 + 0.6 * ph);
            let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 3.0));
            ui.painter().rect_filled(fill_rect, Rounding::same(2.0), lerp(ACCENT, ACCENT_GLOW, ph));
        }
    }

    fn log_section(&mut self, ui: &mut egui::Ui, _t: f64) {
        ui.horizontal(|ui| {
            section_label(ui, "Log");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_btn(ui, "Copy", true).clicked() {
                    ui.output_mut(|o| o.copied_text = self.logger.text());
                }
            });
        });
        ui.add_space(8.0);

        Frame::none()
            .fill(BG_LOG)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        for entry in self.logger.entries() {
                            ui.label(
                                RichText::new(&entry.message)
                                    .font(FontId::new(10.5, FontFamily::Monospace))
                                    .color(log_color(&entry)),
                            );
                        }
                        if self.logger.entries().is_empty() {
                            ui.label(
                                RichText::new("No activity yet.")
                                    .size(10.5)
                                    .color(FG_DIM),
                            );
                        }
                    });
            });
    }
}

// ── Widget helpers ─────────────────────────────────────────────────────────────

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(FontId::new(9.5, FontFamily::Proportional))
            .strong()
            .color(FG_DIM),
    );
}

fn separator(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
}

fn ghost_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(if enabled { FG } else { FG_DIM }))
        .fill(if ui.is_enabled() { BTN_SURFACE } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(1.0, BORDER))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 32.0));
    ui.add_enabled(enabled, btn)
}

fn colored_btn(ui: &mut egui::Ui, label: &str, fill: Color32, enabled: bool, min_size: Vec2) -> egui::Response {
    let btn = egui::Button::new(
            RichText::new(label).size(13.0).strong().color(Color32::WHITE),
        )
        .fill(fill)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(8.0))
        .min_size(min_size);
    ui.add_enabled(enabled, btn)
}

fn log_color(e: &LogEntry) -> Color32 {
    match e.level {
        LogLevel::Ok   => LOG_OK,
        LogLevel::Warn => LOG_WARN,
        LogLevel::Fail => LOG_ERR,
        LogLevel::Info => LOG_INFO,
    }
}
