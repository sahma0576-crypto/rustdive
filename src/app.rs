use crate::ai;
use crate::config::Config;
use crate::os::{input, screen};
use crate::voice;
use eframe::egui;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(PartialEq, Clone)]
pub enum AppStatus {
    Setup,
    Pill,
    Expanded,
}

const BG_DARK: egui::Color32 = egui::Color32::from_rgb(13, 15, 20);
const BG_SURFACE: egui::Color32 = egui::Color32::from_rgb(24, 28, 38);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(48, 55, 72);
const EMBER: egui::Color32 = egui::Color32::from_rgb(249, 115, 22);
const EMBER_DARK: egui::Color32 = egui::Color32::from_rgb(194, 65, 12);
const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(244, 246, 251);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);
const EMERALD: egui::Color32 = egui::Color32::from_rgb(16, 185, 129);
const CRIMSON: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);

pub struct RustDiveApp {
    config: Config,
    status: AppStatus,
    test_result: Arc<Mutex<Option<Result<String, String>>>>,
    is_testing: Arc<AtomicBool>,
    command_text: String,
    fetched_models: Arc<Mutex<Vec<String>>>,
    is_fetching: Arc<AtomicBool>,
    agent_running: Arc<AtomicBool>,
    agent_status: Arc<Mutex<String>>,
    recorder: voice::VoiceRecorder,
    is_transcribing: Arc<AtomicBool>,
    docked_once: bool,
}

impl RustDiveApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = BG_DARK;
        visuals.panel_fill = BG_DARK;
        visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
        visuals.widgets.inactive.bg_fill = BG_SURFACE;
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(35, 41, 56);
        visuals.widgets.active.bg_fill = EMBER_DARK;
        visuals.selection.bg_fill = EMBER;
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        cc.egui_ctx.set_visuals(visuals);

        let mut config = Config::load();
        if config.provider.is_empty() {
            config.provider = "Gemini".to_string();
            config.base_url = concat!("https://generativelanguage.", "https://googleapis.com").to_string();
            config.model_name = "gemini-3.5-flash".to_string();
        }
        let status = if config.is_valid() {
            AppStatus::Pill
        } else {
            AppStatus::Setup
        };

        Self {
            config,
            status,
            test_result: Arc::new(Mutex::new(None)),
            is_testing: Arc::new(AtomicBool::new(false)),
            command_text: String::new(),
            fetched_models: Arc::new(Mutex::new(Vec::new())),
            is_fetching: Arc::new(AtomicBool::new(false)),
            agent_running: Arc::new(AtomicBool::new(false)),
            agent_status: Arc::new(Mutex::new("Ready".to_string())),
            recorder: voice::VoiceRecorder::new(),
            is_transcribing: Arc::new(AtomicBool::new(false)),
            docked_once: false,
        }
    }
    fn dock_top_center(&self, ctx: &egui::Context, width: f32, height: f32) {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        if let Some(monitor_size) = ctx.input(|i| i.viewport().monitor_size) {
            let x = (monitor_size.x - width) * 0.5;
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, 10.0)));
        }
    }

    fn draw_logo(painter: &egui::Painter, center: egui::Pos2, r: f32) {
        painter.circle_filled(center, r + 2.0, egui::Color32::from_rgba_unmultiplied(249, 115, 22, 45));
        painter.circle_filled(center, r, EMBER);
        painter.circle_stroke(
            center + egui::vec2(0.0, -r * 0.1),
            r * 0.56,
            egui::Stroke::new(1.8_f32, egui::Color32::WHITE),
        );
        painter.circle_filled(center + egui::vec2(0.0, r * 0.34), r * 0.18, egui::Color32::WHITE);
    }

    fn icon_button(
        ui: &mut egui::Ui,
        size: f32,
        active_bg: Option<egui::Color32>,
        hover_tip: &str,
        draw_fn: impl FnOnce(&egui::Painter, egui::Pos2, egui::Color32),
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
        let bg = if let Some(c) = active_bg {
            c
        } else if resp.hovered() {
            egui::Color32::from_rgb(38, 44, 60)
        } else {
            egui::Color32::from_rgb(24, 28, 38)
        };
        let fg = if active_bg.is_some() || resp.hovered() {
            egui::Color32::WHITE
        } else {
            TEXT_MUTED
        };
        ui.painter().circle_filled(rect.center(), size * 0.5, bg);
        draw_fn(ui.painter(), rect.center(), fg);
        resp.on_hover_text(hover_tip)
    }

    fn draw_mic_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        p.rect_filled(egui::Rect::from_center_size(c + egui::vec2(0.0, -2.0), egui::vec2(4.5, 8.0)), 2.2, color);
        p.circle_stroke(c + egui::vec2(0.0, -1.0), 4.8, egui::Stroke::new(1.4_f32, color));
        p.line_segment([c + egui::vec2(0.0, 3.8), c + egui::vec2(0.0, 6.5)], egui::Stroke::new(1.5_f32, color));
        p.line_segment([c + egui::vec2(-3.0, 6.5), c + egui::vec2(3.0, 6.5)], egui::Stroke::new(1.5_f32, color));
    }

    fn draw_gear_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        p.circle_stroke(c, 4.2, egui::Stroke::new(1.7_f32, color));
        for i in 0..6 {
            let ang = (i as f32) * std::f32::consts::PI / 3.0;
            let dir = egui::vec2(ang.cos(), ang.sin());
            p.line_segment([c + dir * 4.5, c + dir * 6.5], egui::Stroke::new(1.6_f32, color));
        }
    }

    fn draw_close_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        let d = 3.8;
        p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], egui::Stroke::new(1.7_f32, color));
        p.line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], egui::Stroke::new(1.7_f32, color));
    }

    fn draw_stop_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        p.rect_filled(egui::Rect::from_center_size(c, egui::vec2(7.5, 7.5)), 1.5, color);
    }

    fn toggle_voice(&self, ctx: egui::Context) {
        if !self.recorder.is_recording() {
            match self.recorder.start() {
                Ok(()) => *self.agent_status.lock().unwrap() = "Listening...".to_string(),
                Err(e) => *self.agent_status.lock().unwrap() = format!("Mic err: {}", e.chars().take(20).collect::<String>()),
            }
            ctx.request_repaint();
            return;
        }

        self.is_transcribing.store(true, Ordering::SeqCst);
        *self.agent_status.lock().unwrap() = "Hearing...".to_string();
        ctx.request_repaint();

        let wav_res = self.recorder.stop_and_encode_wav();
        let transcribing = self.is_transcribing.clone();
        let status = self.agent_status.clone();
        let running = self.agent_running.clone();
        let mut config = self.config.clone();
        config.base_url = config.base_url.trim().to_string();
        config.api_key = config.api_key.trim().to_string();
        config.model_name = config.model_name.trim().to_string();

        tokio::spawn(async move {
            match wav_res {
                Ok(wav) => match ai::transcribe_audio(&config, &wav).await {
                    Ok(goal) if !goal.trim().is_empty() => {
                        println!("[RustDive Voice] Heard: {goal}");
                        *status.lock().unwrap() = format!("Heard: {}", goal.chars().take(18).collect::<String>());
                        transcribing.store(false, Ordering::SeqCst);
                        Self::run_agent_loop(goal, config, running, status, ctx);
                        return;
                    }
                    Ok(_) => *status.lock().unwrap() = "Heard nothing".to_string(),
                    Err(e) => {
                        eprintln!("Voice AI Error: {e}");
                        *status.lock().unwrap() = format!("Voice err: {}", e.chars().take(20).collect::<String>());
                    }
                },
                Err(e) => *status.lock().unwrap() = format!("Mic err: {}", e.chars().take(20).collect::<String>()),
            }
            transcribing.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    fn draw_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 16.0, BG_DARK);
        ui.painter().rect_stroke(rect, 16.0, egui::Stroke::new(1.2_f32, BORDER_SUBTLE));

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            let (logo_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
            Self::draw_logo(ui.painter(), logo_rect.center(), 13.0);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("RustDive").size(17.0).strong().color(TEXT_PRIMARY));
                ui.label(egui::RichText::new("Configure AI vision & voice engine").size(11.5).color(TEXT_MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(16.0);
                if Self::icon_button(ui, 26.0, None, "Close", Self::draw_close_icon).clicked() {
                    if self.config.is_valid() {
                        self.status = AppStatus::Pill;
                        self.dock_top_center(ctx, 270.0, 44.0);
                    } else {
                        std::process::exit(0);
                    }
                }
            });
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            for p in ["Gemini", "Yudin", "OpenRouter", "OpenAI", "Local"] {
                let selected = self.config.provider == p;
                let btn = egui::Button::new(
                    egui::RichText::new(p)
                        .size(12.0)
                        .color(if selected { egui::Color32::WHITE } else { TEXT_MUTED }),
                )
                .fill(if selected { EMBER } else { BG_SURFACE })
                .rounding(10.0);
                if ui.add(btn).clicked() {
                    self.config.provider = p.to_string();
                    self.apply_preset();
                }
            }
        });

        ui.add_space(12.0);
        egui::Frame::none()
            .inner_margin(egui::Margin::symmetric(18.0, 0.0))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Base URL").size(11.5).color(TEXT_MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.config.base_url).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)));
                ui.add_space(8.0);

                ui.label(egui::RichText::new("API Key (leave blank for Local Ollama)").size(11.5).color(TEXT_MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.config.api_key).password(true).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)));
                ui.add_space(8.0);

                ui.label(egui::RichText::new("Vision Model").size(11.5).color(TEXT_MUTED));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.config.model_name).desired_width(ui.available_width() - 68.0).margin(egui::vec2(8.0, 6.0)));
                    let fetch_btn = egui::Button::new(egui::RichText::new("Fetch").color(TEXT_PRIMARY)).fill(BG_SURFACE).rounding(8.0);
                    if ui.add_sized([60.0, 28.0], fetch_btn).clicked() && !self.is_fetching.load(Ordering::SeqCst) {
                        self.fetch_models_async(ctx.clone());
                    }
                });

                let models = self.fetched_models.lock().unwrap().clone();
                if !models.is_empty() {
                    ui.add_space(4.0);
                    egui::ComboBox::from_id_salt("fetched_models_combo")
                        .width(ui.available_width())
                        .selected_text("Pick fetched model...")
                        .show_ui(ui, |ui| {
                            for m in models.iter().take(50) {
                                if ui.selectable_label(false, m).clicked() {
                                    self.config.model_name = m.clone();
                                }
                            }
                        });
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let testing = self.is_testing.load(Ordering::SeqCst);
                    let test_btn = egui::Button::new(
                        egui::RichText::new(if testing { "Testing..." } else { "Test Connection" }).color(TEXT_PRIMARY),
                    )
                    .fill(BG_SURFACE)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .rounding(10.0);

                    if ui.add_sized([140.0, 32.0], test_btn).clicked() && !testing {
                        self.test_connection_async(ctx.clone());
                    }

                    ui.add_space(6.0);
                    let save_btn = egui::Button::new(egui::RichText::new("Save & Launch").strong().color(egui::Color32::WHITE))
                        .fill(EMBER)
                        .rounding(10.0);

                    if ui.add_sized([ui.available_width(), 32.0], save_btn).clicked() {
                        self.config.base_url = self.config.base_url.trim().to_string();
                        self.config.api_key = self.config.api_key.trim().to_string();
                        self.config.model_name = self.config.model_name.trim().to_string();
                        if let Err(e) = self.config.save() {
                            *self.test_result.lock().unwrap() = Some(Err(format!("Save failed: {e}")));
                        } else {
                            self.status = AppStatus::Pill;
                            self.dock_top_center(ctx, 270.0, 44.0);
                        }
                    }
                });

                if let Some(res) = self.test_result.lock().unwrap().as_ref() {
                    ui.add_space(6.0);
                    match res {
                        Ok(msg) => ui.colored_label(EMERALD, msg),
                        Err(err) => ui.colored_label(CRIMSON, err),
                    };
                }
            });
    }

    fn draw_pill(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.docked_once {
            self.dock_top_center(ctx, 270.0, 44.0);
            self.docked_once = true;
        }

        let running = self.agent_running.load(Ordering::SeqCst);
        let recording = self.recorder.is_recording();
        let transcribing = self.is_transcribing.load(Ordering::SeqCst);

        let pill_rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(pill_rect, 22.0, BG_DARK);

        let border_color = if recording {
            CRIMSON
        } else if running || transcribing {
            EMBER
        } else {
            BORDER_SUBTLE
        };
        painter.rect_stroke(pill_rect, 22.0, egui::Stroke::new(1.4_f32, border_color));

        let status_txt = self.agent_status.lock().unwrap().clone();

        ui.horizontal_centered(|ui| {
            ui.add_space(9.0);
            let (logo_rect, logo_resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
            Self::draw_logo(ui.painter(), logo_rect.center(), 11.5);

            let dot_color = if recording { CRIMSON } else if running || transcribing { EMBER } else { EMERALD };
            ui.painter().circle_filled(logo_rect.right_bottom() + egui::vec2(-2.0, -2.0), 3.5, dot_color);

            if logo_resp.clicked() && !recording {
                self.status = AppStatus::Expanded;
                self.dock_top_center(ctx, 530.0, 74.0);
            }

            let label_text = if recording || transcribing || running {
                status_txt
            } else {
                "RustDive".to_string()
            };

            let title_resp = ui.add(
                egui::Label::new(egui::RichText::new(label_text).size(13.0).strong().color(TEXT_PRIMARY))
                    .sense(egui::Sense::click_and_drag()),
            );
            if title_resp.dragged() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            } else if title_resp.double_clicked() {
                self.dock_top_center(ctx, 270.0, 44.0);
            } else if title_resp.clicked() && !recording {
                self.status = AppStatus::Expanded;
                self.dock_top_center(ctx, 530.0, 74.0);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                if running {
                    if Self::icon_button(ui, 26.0, Some(CRIMSON), "Stop task", Self::draw_stop_icon).clicked() {
                        self.agent_running.store(false, Ordering::SeqCst);
                        *self.agent_status.lock().unwrap() = "Stopped".to_string();
                    }
                } else {
                    if Self::icon_button(ui, 26.0, None, "Quit RustDive", Self::draw_close_icon).clicked() {
                        std::process::exit(0);
                    }
                    if Self::icon_button(ui, 26.0, None, "Settings", Self::draw_gear_icon).clicked() {
                        self.status = AppStatus::Setup;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(450.0, 355.0)));
                    }
                    let mic_bg = if recording { Some(CRIMSON) } else { None };
                    let mic_tip = if recording { "Send voice command" } else { "Talk (Voice command)" };
                    if Self::icon_button(ui, 26.0, mic_bg, mic_tip, Self::draw_mic_icon).clicked() && !transcribing {
                        self.toggle_voice(ctx.clone());
                    }
                }
            });
        });
    }

    fn draw_expanded(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let recording = self.recorder.is_recording();
        let pill_rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(pill_rect, 18.0, BG_DARK);
        painter.rect_stroke(
            pill_rect,
            18.0,
            egui::Stroke::new(1.5_f32, if recording { CRIMSON } else { EMBER }),
        );

        ui.add_space(7.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let (logo_rect, logo_resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click()); if logo_resp.on_hover_text("Back to home pill").clicked() { self.status = AppStatus::Pill; self.dock_top_center(ctx, 270.0, 44.0); }
            Self::draw_logo(ui.painter(), logo_rect.center(), 11.0);

            let response = ui.add(
                egui::TextEdit::singleline(&mut self.command_text)
                    .hint_text("Ask RustDive to do anything on screen...")
                    .desired_width(ui.available_width() - 142.0)
                    .margin(egui::vec2(8.0, 5.0)),
            );
            response.request_focus();

            let mic_bg = if recording { Some(CRIMSON) } else { None };
            if Self::icon_button(ui, 26.0, mic_bg, "Voice command", Self::draw_mic_icon).clicked() {
                self.toggle_voice(ctx.clone());
                self.status = AppStatus::Pill;
                self.dock_top_center(ctx, 270.0, 44.0);
            }

            let run_btn = egui::Button::new(egui::RichText::new("Run").strong().size(12.0).color(egui::Color32::WHITE))
                .fill(EMBER)
                .rounding(10.0);
            let enter_pressed = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            if (ui.add_sized([46.0, 26.0], run_btn).clicked() || enter_pressed) && !self.command_text.trim().is_empty() {
                let goal = self.command_text.trim().to_string();
                self.command_text.clear();
                self.start_agent(goal, ctx.clone());
                self.status = AppStatus::Pill;
                self.dock_top_center(ctx, 270.0, 44.0);
            }

            if Self::icon_button(ui, 24.0, None, "Collapse", Self::draw_close_icon).clicked() {
                self.status = AppStatus::Pill;
                self.dock_top_center(ctx, 270.0, 44.0);
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(42.0);
            ui.label(egui::RichText::new("Quick:").size(11.0).color(TEXT_MUTED));
            for chip in ["Open Discord", "Search Web", "Open Notepad"] {
                let c_btn = egui::Button::new(egui::RichText::new(chip).size(10.5).color(TEXT_PRIMARY))
                    .fill(BG_SURFACE)
                    .rounding(8.0);
                if ui.add(c_btn).clicked() {
                    self.start_agent(chip.to_string(), ctx.clone());
                    self.status = AppStatus::Pill;
                    self.dock_top_center(ctx, 270.0, 44.0);
                }
            }
        });
    }
    fn start_agent(&self, goal: String, ctx: egui::Context) {
        let mut config = self.config.clone();
        config.base_url = config.base_url.trim().to_string();
        config.api_key = config.api_key.trim().to_string();
        config.model_name = config.model_name.trim().to_string();
        Self::run_agent_loop(goal, config, self.agent_running.clone(), self.agent_status.clone(), ctx);
    }

    fn run_agent_loop(
        goal: String,
        config: Config,
        global_running: Arc<AtomicBool>,
        status: Arc<Mutex<String>>,
        ctx: egui::Context,
    ) {
        println!("[RustDive] Goal: {goal} | Provider: {} | Model: {}", config.provider, config.model_name);
        *status.lock().unwrap() = "Starting...".to_string();
        global_running.store(true, Ordering::SeqCst);

        tokio::spawn(async move {
            let mut history: Vec<String> = Vec::new();
            for step in 1..=12 {
                if !global_running.load(Ordering::SeqCst) {
                    break;
                }
                *status.lock().unwrap() = format!("Step {step} | Looking");
                ctx.request_repaint();

                let shot = match screen::capture_primary_screen() {
                    Ok(s) => s,
                    Err(e) => {
                        *status.lock().unwrap() = format!("Screen err: {e}");
                        break;
                    }
                };

                *status.lock().unwrap() = format!("Step {step} | Thinking");
                ctx.request_repaint();

                let action = match ai::decide_next_action(&config, &goal, &history, &shot.base64_jpeg).await {
                    Ok(a) => a,
                    Err(e) => {
                        *status.lock().unwrap() = format!("AI err: {}", e.chars().take(22).collect::<String>());
                        eprintln!("RustDive AI Error: {e}");
                        break;
                    }
                };

                if let input::AgentAction::Done { summary } = &action {
                    *status.lock().unwrap() = format!("Done | {}", summary.chars().take(18).collect::<String>());
                    break;
                }

                match input::execute_action(&action, shot.width, shot.height) {
                    Ok(log_msg) => {
                        println!("[RustDive] {log_msg}");
                        history.push(log_msg);
                    }
                    Err(e) => {
                        *status.lock().unwrap() = format!("Input err: {e}");
                        break;
                    }
                }

                tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            }
            global_running.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    fn apply_preset(&mut self) {
        match self.config.provider.as_str() {
            "Gemini" => {
                self.config.base_url = concat!("https://generativelanguage.", "https://googleapis.com").to_string();
                self.config.model_name = "gemini-3.5-flash".to_string();
            }
            "Yudin" => {
                self.config.base_url = concat!("https://api.", "yudin.lat/v1/").to_string();
                self.config.model_name = "gemini/gemini-4-helium".to_string();
            }
            "OpenRouter" => {
                self.config.base_url = concat!("https://openrouter.", "ai/api/v1/").to_string();
                self.config.model_name = "google/gemma-4-26b-a4b-it:free".to_string();
            }
            "OpenAI" => {
                self.config.base_url = concat!("https://api.", "https://openai.com").to_string();
                self.config.model_name = "gpt-4o-mini".to_string();
            }
            "Local" => {
                self.config.base_url = "http://localhost:11434/v1/".to_string();
                self.config.model_name = "gemma4:e4b".to_string();
            }
            _ => {}
        }
    }

    fn test_connection_async(&mut self, ctx: egui::Context) {
        self.is_testing.store(true, Ordering::SeqCst);
        let is_testing = self.is_testing.clone();
        let result_store = self.test_result.clone();
        let mut config = self.config.clone();
        config.base_url = config.base_url.trim().to_string();
        config.api_key = config.api_key.trim().to_string();
        config.model_name = config.model_name.trim().to_string();

        tokio::spawn(async move {
            let res = ai::test_connection(&config).await;
            *result_store.lock().unwrap() = Some(res);
            is_testing.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    fn fetch_models_async(&mut self, ctx: egui::Context) {
        self.is_fetching.store(true, Ordering::SeqCst);
        let is_fetching = self.is_fetching.clone();
        let models_store = self.fetched_models.clone();
        let result_store = self.test_result.clone();
        let mut config = self.config.clone();
        config.base_url = config.base_url.trim().to_string();
        config.api_key = config.api_key.trim().to_string();
        config.model_name = config.model_name.trim().to_string();

        tokio::spawn(async move {
            match ai::fetch_models(&config).await {
                Ok(list) => *models_store.lock().unwrap() = list,
                Err(e) => *result_store.lock().unwrap() = Some(Err(e)),
            }
            is_fetching.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for RustDiveApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match self.status {
            AppStatus::Setup => {
                let panel_frame = egui::Frame::none().fill(egui::Color32::TRANSPARENT);
                egui::CentralPanel::default().frame(panel_frame).show(ctx, |ui| {
                    self.draw_setup(ui, ctx);
                });
            }
            AppStatus::Pill | AppStatus::Expanded => {
                let panel_frame = egui::Frame::none().fill(egui::Color32::TRANSPARENT);
                egui::CentralPanel::default().frame(panel_frame).show(ctx, |ui| {
                    if self.status == AppStatus::Pill {
                        self.draw_pill(ui, ctx);
                    } else {
                        self.draw_expanded(ui, ctx);
                    }
                });
            }
        }
    }
}






