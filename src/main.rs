mod audio;
mod config;
mod system;

use audio::{Bridge, Device};
use config::Config;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const DROPOUT_CHECK_SECONDS: u64 = 5;

enum Event {
    Log(String),
    DawPicked(PathBuf),
    Dropouts(usize),
}

struct App {
    base: PathBuf,
    config: Config,
    daw: Option<PathBuf>,
    devices: Vec<Device>,
    bridge: Option<Bridge>,
    log: Vec<String>,
    sender: Sender<Event>,
    events: Receiver<Event>,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let base = config::base_dir();
        let (sender, events) = mpsc::channel();
        let mut log = vec![format!(
            "Settings folder: {}",
            base.join("configs").display()
        )];
        let config = Config::load(&base).unwrap_or_else(|e| {
            log.push(format!("Could not read settings, using defaults: {e}"));
            Config::default()
        });
        let mut app = Self {
            daw: config.daw(&base),
            base,
            config,
            devices: Vec::new(),
            bridge: None,
            log,
            sender,
            events,
        };
        app.refresh_devices();
        app.in_background(ctx, |send| loop {
            thread::sleep(Duration::from_secs(DROPOUT_CHECK_SECONDS));
            let count = system::recent_dropouts(DROPOUT_CHECK_SECONDS);
            if count > 0 {
                send(Event::Dropouts(count));
            }
        });
        app
    }

    fn in_background(
        &self,
        ctx: &egui::Context,
        work: impl FnOnce(&dyn Fn(Event)) + Send + 'static,
    ) {
        let (sender, ctx) = (self.sender.clone(), ctx.clone());
        thread::spawn(move || {
            work(&|event| {
                let _ = sender.send(event);
                ctx.request_repaint();
            })
        });
    }

    fn log(&mut self, message: impl Into<String>) {
        self.log.push(message.into());
    }

    fn save(&mut self) {
        if let Err(e) = self.config.save(&self.base) {
            self.log(format!("Could not save settings: {e}"));
        }
    }

    fn refresh_devices(&mut self) {
        match audio::output_devices() {
            Ok(devices) => {
                self.log(format!("Found {} output devices", devices.len()));
                self.devices = devices;
            }
            Err(e) => self.log(format!("Could not list output devices: {e}")),
        }
    }

    fn output_label(&self) -> String {
        match &self.config.output_device {
            None => "System default".to_owned(),
            Some(name) => self
                .devices
                .iter()
                .find(|d| &d.name == name)
                .map(|d| d.description.clone())
                .unwrap_or_else(|| format!("{name} (not connected)")),
        }
    }

    fn start_bridge(&mut self) {
        self.bridge = None;
        if let Some(name) = self.config.output_device.clone() {
            self.refresh_devices();
            if !self.devices.iter().any(|d| d.name == name) {
                self.log("The selected output is not connected. Choose another one.");
                return;
            }
        }
        match Bridge::start(self.config.output_device.as_deref()) {
            Ok(bridge) => {
                self.bridge = Some(bridge);
                self.log(format!(
                    "Bridge started, playing to: {}",
                    self.output_label()
                ));
            }
            Err(e) => self.log(format!("Could not run pw-loopback: {e}")),
        }
    }

    fn launch_daw(&mut self, ctx: &egui::Context) {
        let Some(path) = self.daw.clone() else {
            return;
        };
        if !path.exists() {
            self.log(format!("DAW not found at: {}", path.display()));
            return;
        }
        match system::launch_daw(&path) {
            Ok(mut child) => {
                self.log(format!("Launching {}", path.display()));
                self.in_background(ctx, move |send| {
                    if let Ok(status) = child.wait() {
                        send(Event::Log(format!("DAW closed ({status})")));
                    }
                });
            }
            Err(e) => self.log(format!("Could not run Wine: {e}")),
        }
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Log(message) => self.log(message),
                Event::DawPicked(path) => {
                    self.config.set_daw(&self.base, path.clone());
                    self.daw = Some(path);
                    self.save();
                }
                Event::Dropouts(count) if self.bridge.is_some() => {
                    self.log(format!("PipeWire reported {count} audio dropouts"));
                }
                Event::Dropouts(_) => {}
            }
        }
        if let Some(status) = self.bridge.as_mut().and_then(Bridge::exited) {
            self.bridge = None;
            self.log(format!(
                "Bridge stopped unexpectedly ({status}). Is PipeWire running?"
            ));
        }
    }

    fn daw_section(&mut self, ui: &mut egui::Ui) {
        ui.strong("DAW");
        ui.horizontal(|ui| {
            if ui.button("Browse...").clicked() {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                let start = self
                    .daw
                    .as_ref()
                    .and_then(|p| p.parent())
                    .filter(|p| p.is_dir())
                    .map_or_else(|| home.join(".wine/drive_c"), |p| p.to_path_buf());
                self.in_background(ui.ctx(), move |send| {
                    let picked = rfd::FileDialog::new()
                        .set_title("Select DAW executable")
                        .set_directory(start)
                        .add_filter("Windows programs", &["exe", "EXE"])
                        .pick_file();
                    if let Some(path) = picked {
                        send(Event::DawPicked(path));
                    }
                });
            }
            let text = match &self.daw {
                Some(path) => path.display().to_string(),
                None => "Choose Ableton Live or another DAW (.exe)".to_owned(),
            };
            ui.add(egui::Label::new(text).truncate());
        });
    }

    fn output_section(&mut self, ui: &mut egui::Ui) {
        ui.strong("Audio output");
        let before = self.config.output_device.clone();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("output")
                .width(420.0)
                .selected_text(self.output_label())
                .show_ui(ui, |ui| {
                    let selected = &mut self.config.output_device;
                    ui.selectable_value(selected, None, "System default");
                    for d in &self.devices {
                        ui.selectable_value(selected, Some(d.name.clone()), &d.description);
                    }
                });
            if ui.button("Refresh").clicked() {
                self.refresh_devices();
            }
        });
        if self.config.output_device != before {
            self.save();
            if self.bridge.is_some() {
                self.start_bridge();
            }
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.bridge.is_some() {
                if colored_button(ui, "Stop bridge", Color32::from_rgb(183, 28, 28)).clicked() {
                    self.bridge = None;
                    self.log("Bridge stopped");
                }
            } else if colored_button(ui, "Start bridge", Color32::from_rgb(46, 125, 50)).clicked() {
                self.start_bridge();
            }
            ui.add_enabled_ui(self.daw.is_some(), |ui| {
                if colored_button(ui, "Launch DAW", Color32::from_rgb(21, 101, 192)).clicked() {
                    self.launch_daw(ui.ctx());
                }
            });
            let boost = ui.button("CPU performance mode").on_hover_text(
                "Can reduce clicks and pops. Asks for your password; lasts until reboot.",
            );
            if boost.clicked() {
                self.in_background(ui.ctx(), |send| {
                    send(Event::Log(match system::set_cpu_performance_mode() {
                        Ok(()) => "CPU performance mode is on until reboot".to_owned(),
                        Err(e) => format!("Could not change CPU mode: {e}"),
                    }))
                });
            }
        });
    }
}

fn colored_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).size(15.0))
            .fill(color)
            .min_size(egui::vec2(130.0, 34.0)),
    )
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Atmos Bridge Hub");
            ui.add_space(10.0);
            self.daw_section(ui);
            ui.add_space(10.0);
            self.output_section(ui);
            ui.add_space(14.0);
            self.controls(ui);
            ui.add_space(6.0);
            ui.label(format!(
                "In your DAW, set the audio output to {}.",
                audio::SINK_NAME
            ));
            ui.separator();
            ui.strong("Status");
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.label(RichText::new(line).monospace());
                    }
                });
        });
        if self.bridge.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([700.0, 480.0])
            .with_min_inner_size([560.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Atmos Bridge Hub",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
