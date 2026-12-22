use crate::ai;
use crate::config::Config;
use crate::os::{input, screen};
use crate::voice::VoiceRecorder;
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
    docked_once: bool,
    recorder: VoiceRecorder,
    is_transcribing: Arc<AtomicBool>,
    pending_voice_goal: Arc<Mutex<Option<String>>>,
}

impl RustDiveApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut config = Config::load();
        if config.provider.is_empty() {
            config.provider = "Gemini".to_string();
            config.base_url = "https://generativelanguage.googleapis.com/v1beta/openai/".to_string();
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
            docked_once: false,
            recorder: VoiceRecorder::new(),
            is_transcribing: Arc::new(AtomicBool::new(false)),
            pending_voice_goal: Arc::new(Mutex::new(None)),
        }
    }

    fn dock_top_center(&self, ctx: &egui::Context, width: f32, height: f32) {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        if let Some(monitor_size) = ctx.input(|i| i.viewport().monitor_size) {
            let x = (monitor_size.x - width) * 0.5;
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, 8.0)));
        }
    }

    fn draw_logo(painter: &egui::Painter, center: egui::Pos2, r: f32) {
        painter.circle_filled(center, r, egui::Color32::from_rgb(249, 115, 22));
        painter.circle_stroke(
            center + egui::vec2(0.0, -r * 0.1),
            r * 0.58,
            egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
        );
        painter.circle_filled(center + egui::vec2(0.0, r * 0.35), r * 0.18, egui::Color32::WHITE);
    }

    fn toggle_voice(&mut self, ctx: &egui::Context) {
        if self.recorder.is_recording() {
            match self.recorder.stop_and_encode_wav() {
                Ok(wav) => {
                    self.is_transcribing.store(true, Ordering::SeqCst);
                    *self.agent_status.lock().unwrap() = "Transcribing...".to_string();
                    let is_trans = self.is_transcribing.clone();
                    let status = self.agent_status.clone();
                    let pending = self.pending_voice_goal.clone();
                    let mut config = self.config.clone(); config.base_url = config.base_url.trim().to_string(); config.api_key = config.api_key.trim().to_string(); config.model_name = config.model_name.trim().to_string();
                    let ctx_clone = ctx.clone();

                    tokio::spawn(async move {
                        match ai::transcribe_audio(&config, &wav).await {
                            Ok(spoken) if !spoken.is_empty() => {
                                println!("[RustDive Voice] Heard: {spoken}");
                                *pending.lock().unwrap() = Some(spoken);
                            }
                            Ok(_) => {
                                *status.lock().unwrap() = "Heard nothing".to_string();
                            }
                            Err(e) => {
                                eprintln!("[RustDive Voice Error] {e}");
                                *status.lock().unwrap() = format!("Mic AI err: {}", e.chars().take(20).collect::<String>());
                            }
                        }
                        is_trans.store(false, Ordering::SeqCst);
                        ctx_clone.request_repaint();
                    });
                }
                Err(e) => {
                    *self.agent_status.lock().unwrap() = e;
                }
            }
        } else if let Err(e) = self.recorder.start() {
            *self.agent_status.lock().unwrap() = e;
        } else {
            *self.agent_status.lock().unwrap() = "Listening...".to_string();
        }
    }

    fn draw_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::window(ui.style()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("Setup RustDive");
                ui.add_space(10.0);

                egui::Grid::new("setup_grid")
                    .num_columns(2)
                    .spacing([10.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Provider:");
                        egui::ComboBox::from_id_salt("provider_combo")
                            .selected_text(&self.config.provider)
                            .show_ui(ui, |ui| {
                                for p in ["Gemini", "Yudin", "OpenRouter", "OpenAI", "Local"] {
                                    if ui
                                        .selectable_value(&mut self.config.provider, p.to_string(), p)
                                        .clicked()
                                    {
                                        self.apply_preset();
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Base URL:");
                        ui.text_edit_singleline(&mut self.config.base_url);
                        ui.end_row();

                        ui.label("API Key:");
                        ui.add(egui::TextEdit::singleline(&mut self.config.api_key).password(true));
                        ui.end_row();

                        ui.label("Model Name:");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.config.model_name);
                            if ui.button("Fetch").clicked() && !self.is_fetching.load(Ordering::SeqCst) {
                                self.fetch_models_async(ctx.clone());
                            }
                        });
                        ui.end_row();
                    });

                let models = self.fetched_models.lock().unwrap().clone();
                if !models.is_empty() {
                    egui::ComboBox::from_id_salt("fetched_models_combo")
                        .selected_text("Pick fetched model...")
                        .show_ui(ui, |ui| {
                            for m in models.iter().take(40) {
                                if ui.selectable_label(false, m).clicked() {
                                    self.config.model_name = m.clone();
                                }
                            }
                        });
                }

                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    let testing = self.is_testing.load(Ordering::SeqCst);
                    if ui
                        .add_enabled(!testing, egui::Button::new(if testing { "Testing..." } else { "Test Connection" }))
                        .clicked()
                    {
                        self.test_connection_async(ctx.clone());
                    }

                    if ui.button("Save & Launch").clicked() {
                        self.config.base_url = self.config.base_url.trim().to_string(); self.config.api_key = self.config.api_key.trim().to_string(); self.config.model_name = self.config.model_name.trim().to_string(); if let Err(e) = self.config.save() {
                            *self.test_result.lock().unwrap() = Some(Err(format!("Save failed: {e}")));
                        } else {
                            self.status = AppStatus::Pill;
                            self.dock_top_center(ctx, 275.0, 42.0);
                        }
                    }

                    if ui.button("Quit").clicked() {
                        std::process::exit(0);
                    }
                });

                if let Some(res) = self.test_result.lock().unwrap().as_ref() {
                    ui.add_space(6.0);
                    match res {
                        Ok(msg) => ui.colored_label(egui::Color32::GREEN, msg),
                        Err(err) => ui.colored_label(egui::Color32::RED, err),
                    };
                }
            });
        });
    }

    fn draw_pill(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.docked_once {
            self.dock_top_center(ctx, 275.0, 42.0);
            self.docked_once = true;
        }

        let recording = self.recorder.is_recording();
        let transcribing = self.is_transcribing.load(Ordering::SeqCst);
        let running = self.agent_running.load(Ordering::SeqCst);
        let status_txt = self.agent_status.lock().unwrap().clone();

        let pill_rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(pill_rect, 21.0, egui::Color32::from_rgba_unmultiplied(20, 22, 28, 235));
        let border_color = if recording {
            egui::Color32::from_rgb(239, 68, 68)
        } else {
            egui::Color32::from_gray(75)
        };
        painter.rect_stroke(pill_rect, 21.0, egui::Stroke::new(1.2_f32, border_color));

        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            let (logo_rect, logo_resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
            Self::draw_logo(ui.painter(), logo_rect.center(), 12.0);

            if logo_resp.clicked() && !recording {
                self.status = AppStatus::Expanded;
                self.dock_top_center(ctx, 480.0, 48.0);
            }

            let label_text = if recording || transcribing || running {
                status_txt
            } else {
                "RustDive".to_string()
            };
            if ui
                .add(
                    egui::Label::new(egui::RichText::new(label_text).color(egui::Color32::WHITE))
                        .sense(egui::Sense::click()),
                )
                .clicked()
                && !recording
            {
                self.status = AppStatus::Expanded;
                self.dock_top_center(ctx, 480.0, 48.0);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                if running {
                    if ui.small_button("Stop").clicked() {
                        self.agent_running.store(false, Ordering::SeqCst);
                        *self.agent_status.lock().unwrap() = "Stopped".to_string();
                    }
                } else {
                    if ui.small_button("X").on_hover_text("Quit RustDive").clicked() {
                        std::process::exit(0);
                    }
                    if ui.small_button("Gear").clicked() {
                        self.status = AppStatus::Setup;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(420.0, 300.0)));
                    }
                    let talk_btn = if recording {
                        egui::Button::new(egui::RichText::new("Send Voice").color(egui::Color32::WHITE))
                            .fill(egui::Color32::from_rgb(220, 38, 38))
                    } else {
                        egui::Button::new("Talk")
                    };
                    if ui.add_enabled(!transcribing, talk_btn).clicked() {
                        self.toggle_voice(ctx);
                    }
                }
            });
        });
    }

    fn draw_expanded(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let recording = self.recorder.is_recording();
        let transcribing = self.is_transcribing.load(Ordering::SeqCst);

        let pill_rect = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(pill_rect, 22.0, egui::Color32::from_rgba_unmultiplied(20, 22, 28, 245));
        painter.rect_stroke(pill_rect, 22.0, egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(249, 115, 22)));

        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            let (logo_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            Self::draw_logo(ui.painter(), logo_rect.center(), 11.0);

            let hint = if recording {
                "Listening... click Send Voice when done"
            } else if transcribing {
                "Transcribing voice..."
            } else {
                "Type a task or click Talk..."
            };

            let response = ui.add(
                egui::TextEdit::singleline(&mut self.command_text)
                    .hint_text(hint)
                    .desired_width(ui.available_width() - 145.0),
            );
            if !recording {
                response.request_focus();
            }

            let talk_btn = if recording {
                egui::Button::new(egui::RichText::new("Send").color(egui::Color32::WHITE))
                    .fill(egui::Color32::from_rgb(220, 38, 38))
            } else {
                egui::Button::new("Talk")
            };
            if ui.add_enabled(!transcribing, talk_btn).clicked() {
                self.toggle_voice(ctx);
                if !self.recorder.is_recording() {
                    self.status = AppStatus::Pill;
                    self.dock_top_center(ctx, 275.0, 42.0);
                }
            }

            let enter_pressed = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Go").clicked() || enter_pressed) && !self.command_text.trim().is_empty() {
                let goal = self.command_text.trim().to_string();
                self.command_text.clear();
                self.start_agent(goal, ctx.clone());
                self.status = AppStatus::Pill;
                self.dock_top_center(ctx, 275.0, 42.0);
            }

            if ui.button("X").clicked() {
                self.status = AppStatus::Pill;
                self.dock_top_center(ctx, 275.0, 42.0);
            }
        });
    }

    fn start_agent(&self, goal: String, ctx: egui::Context) {
        println!("[RustDive] Goal: {goal} | Provider: {} | Model: {}", self.config.provider, self.config.model_name);
        let status = self.agent_status.clone();
        let mut config = self.config.clone(); config.base_url = config.base_url.trim().to_string(); config.api_key = config.api_key.trim().to_string(); config.model_name = config.model_name.trim().to_string();

        *status.lock().unwrap() = "Starting...".to_string();
        self.agent_running.store(true, Ordering::SeqCst);
        let global_running = self.agent_running.clone();

        tokio::spawn(async move {
            let mut history: Vec<String> = Vec::new();
            for step in 1..=12 {
                if !global_running.load(Ordering::SeqCst) {
                    break;
                }
                *status.lock().unwrap() = format!("Step {step}: Looking...");
                ctx.request_repaint();

                let shot = match screen::capture_primary_screen() {
                    Ok(s) => s,
                    Err(e) => {
                        *status.lock().unwrap() = format!("Screen err: {e}");
                        break;
                    }
                };

                *status.lock().unwrap() = format!("Step {step}: Thinking...");
                ctx.request_repaint();

                let action = match ai::decide_next_action(&config, &goal, &history, &shot.base64_jpeg).await {
                    Ok(a) => a,
                    Err(e) => {
                        *status.lock().unwrap() = format!("AI err: {}", e.chars().take(28).collect::<String>());
                        eprintln!("RustDive AI Error: {e}");
                        break;
                    }
                };

                if let input::AgentAction::Done { summary } = &action {
                    *status.lock().unwrap() = format!("Done: {}", summary.chars().take(22).collect::<String>());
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
                self.config.base_url = "https://generativelanguage.googleapis.com/v1beta/openai/".to_string();
                self.config.model_name = "gemini-3.5-flash".to_string();
            }
            "Yudin" => { self.config.base_url = "https://yudin.lat".to_string(); self.config.model_name = "gemini/gemini-4-helium".to_string(); } "OpenRouter" => {
                self.config.base_url = "https://openrouter.ai/api/v1/".to_string();
                self.config.model_name = "google/gemma-4-26b-a4b-it:free".to_string();
            }
            "OpenAI" => {
                self.config.base_url = "https://api.openai.com/v1/".to_string();
                self.config.model_name = "gpt-4o-mini".to_string();
            }
            "Local" => {
                self.config.base_url = "http://localhost:11434/v1/".to_string();
                self.config.model_name = "llama3.2-vision".to_string();
            }
            _ => {}
        }
    }

    fn test_connection_async(&mut self, ctx: egui::Context) {
        self.is_testing.store(true, Ordering::SeqCst);
        let is_testing = self.is_testing.clone();
        let result_store = self.test_result.clone();
        let mut config = self.config.clone(); config.base_url = config.base_url.trim().to_string(); config.api_key = config.api_key.trim().to_string(); config.model_name = config.model_name.trim().to_string();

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
        let mut config = self.config.clone(); config.base_url = config.base_url.trim().to_string(); config.api_key = config.api_key.trim().to_string(); config.model_name = config.model_name.trim().to_string();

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
        if let Some(spoken_goal) = self.pending_voice_goal.lock().unwrap().take() {
            self.start_agent(spoken_goal, ctx.clone());
        }

        match self.status {
            AppStatus::Setup => {
                egui::CentralPanel::default().show(ctx, |ui| {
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


