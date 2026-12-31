//! The desktop window.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;

use crate::job::{self, Done, HEIGHTS, Info, Quality, Running, Spec, Task};

#[derive(Default)]
struct App {
    spec: Spec,
    info: Option<Info>,
    running: Option<Running>,
    done: Option<Done>,
    error: String,
    picking: Option<mpsc::Receiver<Option<PathBuf>>>,
}

impl App {
    fn open(&mut self, path: PathBuf) {
        self.done = None;
        self.error.clear();
        self.spec.input = path.to_string_lossy().into_owned();
        match job::probe(&path) {
            Ok(i) => self.info = Some(i),
            Err(e) => {
                self.info = None;
                self.error = e;
            }
        }
    }

    fn run(&mut self) {
        self.done = None;
        self.error.clear();
        let Some(info) = &self.info else { return };
        match job::plan(&self.spec, info).and_then(job::start) {
            Ok(r) => self.running = Some(r),
            Err(e) => self.error = e,
        }
    }
}

fn describe(i: &Info) -> String {
    let mut parts = Vec::new();
    if let Some(v) = &i.video {
        parts.push(format!("{}×{} {v}", i.width, i.height));
    }
    if let Some(a) = &i.audio {
        parts.push(format!("{a} audio"));
    }
    let s = i.duration as u64;
    parts.push(format!("{}:{:02}", s / 60, s % 60));
    parts.join("  ·  ")
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(path) = self.picking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.picking = None;
            if let Some(p) = path {
                self.open(p);
            }
        }
        if let Some(result) = self.running.as_mut().and_then(Running::poll) {
            self.running = None;
            match result {
                Ok(d) => self.done = Some(d),
                Err(e) => self.error = e,
            }
        }
        let busy = self.running.is_some();
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = dropped.filter(|_| !busy) {
            self.open(p);
        }
        if busy || self.picking.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 12.0);
            ui.spacing_mut().button_padding = egui::vec2(14.0, 8.0);
            ui.add_enabled_ui(!busy, |ui| {
                let name = PathBuf::from(&self.spec.input)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
                let title = name.unwrap_or_else(|| "Drop a video or audio file here".into());
                let zone = egui::Button::new(egui::RichText::new(title).size(18.0))
                    .min_size(egui::vec2(ui.available_width(), 90.0))
                    .wrap();
                if ui.add(zone).on_hover_text("Click to browse").clicked() && self.picking.is_none() {
                    let (send, recv) = mpsc::channel();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = send.send(rfd::FileDialog::new().pick_file());
                        ctx.request_repaint();
                    });
                    self.picking = Some(recv);
                }
                if let Some(i) = &self.info {
                    ui.weak(describe(i));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for t in Task::ALL {
                        if ui.selectable_value(&mut self.spec.task, t, t.label()).changed() {
                            self.done = None;
                            self.error.clear();
                        }
                    }
                });
                ui.weak(self.spec.task.about());
                let task = self.spec.task;
                ui.horizontal(|ui| {
                    if task.uses_start() {
                        ui.label("Start");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.spec.start)
                                .hint_text("0:00")
                                .desired_width(80.0),
                        );
                    }
                    if task.uses_end() {
                        ui.label("End");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.spec.end)
                                .hint_text("end")
                                .desired_width(80.0),
                        );
                    }
                });
                if task == Task::Compress {
                    ui.horizontal(|ui| {
                        ui.label("Height");
                        for h in HEIGHTS {
                            ui.selectable_value(&mut self.spec.height, h, h.map_or("same".into(), |h| format!("{h}p")));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Quality");
                        for q in Quality::ALL {
                            ui.selectable_value(&mut self.spec.quality, q, q.id());
                        }
                    });
                }
                if task == Task::Convert {
                    ui.horizontal(|ui| {
                        ui.label("To");
                        for f in ["mp4", "mkv"] {
                            ui.selectable_value(&mut self.spec.to, f, f);
                        }
                    });
                }
            });
            ui.separator();
            match &self.running {
                Some(r) => {
                    let bar = match r.fraction() {
                        Some(p) => egui::ProgressBar::new(p as f32).show_percentage(),
                        None => egui::ProgressBar::new(1.0).animate(true).text("working"),
                    };
                    ui.add(bar);
                    if ui.button("Cancel").clicked() {
                        self.running = None; // dropping it cancels
                        self.error = "Cancelled".into();
                    }
                }
                None => {
                    let go = egui::Button::new(egui::RichText::new(self.spec.task.label()).size(16.0));
                    if ui.add_enabled(self.info.is_some(), go).clicked() {
                        self.run();
                    }
                }
            }
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
            if let Some(d) = &self.done {
                ui.label(format!("Saved {}", d.summary()));
                if ui.button("Open folder").clicked()
                    && let Some(dir) = d.output.parent()
                    && let Err(e) = std::process::Command::new("xdg-open").arg(dir).spawn()
                {
                    self.error = format!("Could not open the folder: {e}");
                }
            }
        });
    }
}

pub fn run(input: Option<String>) -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 540.0])
            .with_min_inner_size([480.0, 460.0])
            .with_app_id("dab"),
        ..Default::default()
    };
    // winit cannot receive dropped files on Wayland, so use XWayland when there is one.
    if std::env::var_os("DISPLAY").is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            b.with_x11();
        }));
    }
    eframe::run_native(
        "dab",
        options,
        Box::new(move |_| {
            let mut app = App::default();
            if let Some(i) = input {
                app.open(job::clean_path(&i));
            }
            Ok(Box::new(app))
        }),
    )
}
