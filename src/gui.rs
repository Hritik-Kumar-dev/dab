//! The desktop window.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use eframe::egui::{self, CornerRadius, RichText, Stroke, vec2};

use crate::job::{self, Done, HEIGHTS, Info, Quality, Running, Spec, Task};
use crate::theme::{self, ACCENT, ACCENT_SOFT, MUTED, RED};

/// A finished or running job, as the progress screen sees it.
struct Job {
    running: Option<Running>,
    result: Option<Result<Done, String>>,
    /// What the bar shows; it glides so that even an instant job is seen to happen.
    bar: f32,
    age: f32,
}

#[derive(Default)]
struct App {
    spec: Spec,
    info: Option<Info>,
    size: u64,
    /// The chosen range in seconds.
    from: f64,
    to: f64,
    job: Option<Job>,
    done: Option<Done>,
    error: String,
    picking: Option<mpsc::Receiver<Option<PathBuf>>>,
    loading: Option<mpsc::Receiver<Option<Vec<u8>>>>,
    preview: Option<egui::TextureHandle>,
}

fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn usable(task: Task, info: &Info) -> bool {
    match task {
        Task::Compress | Task::Gif | Task::Thumb => info.video.is_some(),
        Task::Audio | Task::Mp3 | Task::Wav => info.audio.is_some(),
        Task::Trim | Task::Convert => true,
    }
}

impl App {
    fn open(&mut self, path: PathBuf) {
        self.error.clear();
        match job::probe(&path) {
            Ok(info) => {
                if !usable(self.spec.task, &info) {
                    self.spec.task = if info.video.is_some() {
                        Task::Compress
                    } else {
                        Task::Audio
                    };
                }
                self.spec.input = path.to_string_lossy().into_owned();
                self.size = path.metadata().map(|m| m.len()).unwrap_or(0);
                self.done = None;
                self.preview = None;
                self.loading = None;
                if info.video.is_some() {
                    let (send, recv) = mpsc::channel();
                    let duration = info.duration;
                    std::thread::spawn(move || {
                        let _ = send.send(job::preview(&path, duration));
                    });
                    self.loading = Some(recv);
                }
                self.info = Some(info);
                self.reset_range();
            }
            Err(e) => self.error = e,
        }
    }

    fn reset_range(&mut self) {
        let duration = self.info.as_ref().map_or(0.0, |i| i.duration);
        self.from = 0.0;
        self.to = if self.spec.task == Task::Gif {
            duration.min(5.0)
        } else {
            duration
        };
    }

    /// The options as the engine wants them.
    fn spec_now(&self) -> Spec {
        let duration = self.info.as_ref().map_or(0.0, |i| i.duration);
        let mut spec = self.spec.clone();
        spec.start = if self.from > 0.05 {
            format!("{:.1}", self.from)
        } else {
            String::new()
        };
        spec.end = if self.to < duration - 0.05 {
            format!("{:.1}", self.to)
        } else {
            String::new()
        };
        spec
    }

    fn run(&mut self) {
        self.error.clear();
        let Some(info) = &self.info else { return };
        match job::plan(&self.spec_now(), info).and_then(job::start) {
            Ok(r) => {
                self.job = Some(Job {
                    running: Some(r),
                    result: None,
                    bar: 0.0,
                    age: 0.0,
                })
            }
            Err(e) => self.error = e,
        }
    }

    fn choose(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() {
            return;
        }
        let (send, recv) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(rfd::FileDialog::new().pick_file());
            ctx.request_repaint();
        });
        self.picking = Some(recv);
    }

    /// Takes in what happened since the last frame.
    fn update(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.picking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.picking = None;
            if let Some(p) = path {
                self.open(p);
            }
        }
        if let Some(pixels) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            self.preview = pixels.map(|p| {
                let image = egui::ColorImage::from_rgba_unmultiplied(job::PREVIEW, &p);
                ctx.load_texture("preview", image, egui::TextureOptions::LINEAR)
            });
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = dropped.filter(|_| self.job.is_none()) {
            self.open(p);
        }

        if let Some(job) = &mut self.job {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            job.age += dt;
            if let Some(result) = job.running.as_mut().and_then(Running::poll) {
                job.running = None;
                job.result = Some(result);
            }
            let target = match &job.running {
                // smear reports nothing, so creep towards the end until it is done.
                Some(r) => r
                    .fraction()
                    .map_or(0.9 * (1.0 - (-job.age / 2.0).exp()), |f| f as f32 * 0.98),
                None => 1.0,
            };
            job.bar = (job.bar + dt * 2.5).min(target.max(job.bar));
            if job.running.is_none() && (job.bar >= 1.0 || matches!(job.result, Some(Err(_)))) {
                match self.job.take().and_then(|j| j.result) {
                    Some(Ok(done)) => self.done = Some(done),
                    Some(Err(e)) => self.error = e,
                    None => {}
                }
            }
        }
        if self.job.is_some() || self.picking.is_some() || self.loading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let height = ui.available_height() - 40.0;
        egui::Frame::new()
            .fill(if hovering { ACCENT_SOFT } else { theme::CARD })
            .stroke(Stroke::new(2.0, if hovering { ACCENT } else { theme::LINE }))
            .corner_radius(CornerRadius::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(height);
                ui.vertical_centered(|ui| {
                    ui.add_space((height / 2.0 - 100.0).max(10.0));
                    ui.label(RichText::new("Drop your video or audio here").size(22.0));
                    ui.label(theme::muted(
                        "Cut it, shrink it, or pull the sound out. Your original is never changed.",
                    ));
                    ui.add_space(14.0);
                    if theme::primary(ui, "Choose a file", 200.0, true).clicked() {
                        self.choose(ui.ctx());
                    }
                });
            });
    }

    fn file_card(&mut self, ui: &mut egui::Ui) {
        let Some(info) = &self.info else { return };
        let mut facts = Vec::new();
        if info.video.is_some() {
            facts.push(format!("{} × {}", info.width, info.height));
        }
        let s = info.duration as u64;
        facts.push(format!("{}:{:02}", s / 60, s % 60));
        facts.push(job::human(self.size));
        let name = file_name(Path::new(&self.spec.input));
        let mut change = false;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                let size = vec2(112.0, 63.0);
                match &self.preview {
                    Some(t) => {
                        ui.add(egui::Image::new((t.id(), size)).corner_radius(CornerRadius::same(8)));
                    }
                    None => {
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().rect_filled(rect, CornerRadius::same(8), ACCENT_SOFT);
                        let kind = if self.info.as_ref().is_some_and(|i| i.video.is_some()) {
                            "VIDEO"
                        } else {
                            "AUDIO"
                        };
                        let font = egui::FontId::proportional(13.0);
                        ui.painter()
                            .text(rect.center(), egui::Align2::CENTER_CENTER, kind, font, ACCENT);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    change = ui.button("Change file").clicked();
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(RichText::new(name).size(16.0)).truncate());
                        ui.label(theme::muted(facts.join("   •   ")));
                    });
                });
            });
        });
        if change {
            self.choose(ui.ctx());
        }
    }

    fn actions(&mut self, ui: &mut egui::Ui) {
        let Some(info) = &self.info else { return };
        let width = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0;
        let mut picked = None;
        for row in Task::ALL.chunks(4) {
            ui.horizontal(|ui| {
                for &t in row {
                    if theme::tile(ui, t, self.spec.task == t, usable(t, info), vec2(width, 78.0)).clicked() {
                        picked = Some(t);
                    }
                }
            });
        }
        if let Some(t) = picked.filter(|t| *t != self.spec.task) {
            self.spec.task = t;
            self.error.clear();
            self.reset_range();
        }
    }

    fn options(&mut self, ui: &mut egui::Ui) {
        let task = self.spec.task;
        let duration = self.info.as_ref().map_or(0.0, |i| i.duration);
        theme::card(ui, |ui| {
            ui.label(theme::muted(task.about()));
            let slider = |ui: &mut egui::Ui, label: &str, value: &mut f64| {
                ui.horizontal(|ui| {
                    ui.add_sized([64.0, 30.0], egui::Label::new(theme::muted(label)));
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(100.0);
                    let s = egui::Slider::new(value, 0.0..=duration)
                        .trailing_fill(true)
                        .custom_formatter(|v, _| clock(v))
                        .custom_parser(|t| job::parse_time(t).ok().flatten());
                    ui.add(s).changed()
                })
                .inner
            };
            if task.uses_start() {
                let moved = slider(
                    ui,
                    if task == Task::Thumb { "Frame at" } else { "Start" },
                    &mut self.from,
                );
                if moved && task.uses_end() {
                    self.to = self.to.max(self.from);
                }
            }
            if task.uses_end() && slider(ui, "End", &mut self.to) {
                self.from = self.from.min(self.to);
            }
            match task {
                Task::Compress => {
                    let source = self.info.as_ref().map_or(0, |i| i.height);
                    let heights: Vec<_> = HEIGHTS
                        .iter()
                        .filter(|h| h.is_none_or(|h| h < source))
                        .map(|h| (*h, h.map_or("Original".into(), |h| format!("{h}p"))))
                        .collect();
                    theme::segmented(ui, "Size", &mut self.spec.height, &heights);
                    let qualities = [
                        (Quality::Small, "Smallest"),
                        (Quality::Balanced, "Balanced"),
                        (Quality::Good, "Best"),
                    ];
                    theme::segmented(
                        ui,
                        "Quality",
                        &mut self.spec.quality,
                        &qualities.map(|(q, n)| (q, n.to_string())),
                    );
                }
                Task::Convert => {
                    theme::segmented(
                        ui,
                        "To",
                        &mut self.spec.to,
                        &[("mp4", "MP4".into()), ("mkv", "MKV".into())],
                    );
                }
                _ => {}
            }
        });
    }

    fn working(&mut self, ui: &mut egui::Ui) {
        let Some(job) = &self.job else { return };
        let (bar, name) = (job.bar, file_name(Path::new(&self.spec.input)));
        let mut cancel = false;
        ui.add_space(ui.available_height() / 4.0);
        theme::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("{}…", self.spec.task.label())).size(20.0));
                ui.label(theme::muted(name));
                ui.add_space(8.0);
                ui.add(
                    egui::ProgressBar::new(bar)
                        .desired_height(14.0)
                        .fill(ACCENT)
                        .corner_radius(CornerRadius::same(7)),
                );
                ui.label(RichText::new(format!("{:.0}%", bar * 100.0)).size(16.0).color(ACCENT));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel {
            self.job = None; // dropping the job stops it
            self.error = "Cancelled. Nothing was saved.".into();
        }
    }

    fn success(&mut self, ui: &mut egui::Ui) {
        let Some(done) = &self.done else { return };
        let output = done.output.clone();
        let detail = format!(
            "Was {}, now {}   •   {:.1} seconds with {}",
            job::human(self.size),
            job::human(done.bytes),
            done.seconds,
            done.engine
        );
        let (mut again, mut open) = (false, None);
        ui.add_space(ui.available_height() / 8.0);
        theme::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(10.0);
                theme::check(ui, 34.0);
                ui.label(RichText::new("All done!").size(24.0));
                ui.label(RichText::new(file_name(&output)).size(15.0));
                ui.label(theme::muted(detail));
                ui.label(theme::muted("Saved next to your original file."));
                ui.add_space(10.0);
                if theme::primary(ui, "Open file", 240.0, true).clicked() {
                    open = Some(output.clone());
                }
                if ui
                    .add(egui::Button::new("Show in folder").min_size(vec2(240.0, 36.0)))
                    .clicked()
                {
                    open = output.parent().map(Path::to_path_buf);
                }
                if ui
                    .add(egui::Button::new("Do something else").min_size(vec2(240.0, 36.0)))
                    .clicked()
                {
                    again = true;
                }
            });
        });
        if let Some(target) = open
            && let Err(e) = open::that_detached(target)
        {
            self.error = format!("Could not open it: {e}");
        }
        if again {
            self.done = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.update(&ctx);
        let editing = self.job.is_none() && self.done.is_none() && self.info.is_some();

        let bar = egui::Frame::new()
            .fill(theme::CARD)
            .inner_margin(egui::Margin::symmetric(20, 12));
        egui::Panel::top("header").frame(bar).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("dab").size(22.0).color(ACCENT));
                ui.label(RichText::new("quick video and audio tools").color(MUTED));
            });
        });
        if editing {
            egui::Panel::bottom("go").frame(bar).show(ui, |ui| {
                if !self.error.is_empty() {
                    ui.colored_label(RED, &self.error);
                }
                let spec = self.spec_now();
                let ready = spec.task != Task::Trim || !(spec.start.is_empty() && spec.end.is_empty());
                let text = if ready {
                    self.spec.task.label()
                } else {
                    "Move Start or End to cut"
                };
                let width = ui.available_width();
                if ui
                    .vertical_centered_justified(|ui| theme::primary(ui, text, width, ready))
                    .inner
                    .clicked()
                {
                    self.run();
                }
            });
        }
        let body = egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::same(20));
        egui::CentralPanel::default().frame(body).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if self.job.is_some() {
                    self.working(ui);
                } else if self.done.is_some() {
                    self.success(ui);
                } else if self.info.is_some() {
                    self.file_card(ui);
                    self.actions(ui);
                    self.options(ui);
                } else {
                    self.welcome(ui);
                }
                if !editing && !self.error.is_empty() {
                    ui.colored_label(RED, &self.error);
                }
            });
        });
    }
}

/// Started from a shortcut, Windows gives the program a console that nobody needs.
#[cfg(windows)]
fn close_own_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut ids = [0u32; 2];
    // SAFETY: the buffer and its length match, and FreeConsole takes nothing.
    unsafe {
        // Only when this program is alone in it, so a terminal keeps its console.
        if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == 1 {
            FreeConsole();
        }
    }
}

const SIZE: [f32; 2] = [660.0, 720.0];

pub fn run(input: Option<String>) -> eframe::Result {
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_min_inner_size([560.0, 560.0])
            .with_app_id("dab"),
        ..Default::default()
    };
    // winit cannot receive dropped files on Wayland, so use XWayland when there is one.
    #[cfg(all(unix, not(target_os = "macos")))]
    if std::env::var_os("DISPLAY").is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            b.with_x11();
        }));
    }
    #[cfg(windows)]
    close_own_console();
    eframe::run_native(
        "dab",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            let mut app = App::default();
            if let Some(i) = input {
                app.open(job::clean_path(&i));
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    /// A three second clip in its own folder, or `None` without ffmpeg.
    fn clip(name: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("dab-gui-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("holiday.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30",
                "-f",
                "lavfi",
            ])
            .args(["-i", "sine", "-t", "3", "-pix_fmt", "yuv420p", "-c:a", "aac"])
            .arg(&path)
            .status();
        let made = made.is_ok_and(|s| s.success());
        assert!(made || std::env::var_os("CI").is_none(), "CI needs ffmpeg");
        made.then_some(path)
    }

    fn harness(file: Option<&Path>) -> Harness<'static, App> {
        let file = file.map(Path::to_path_buf);
        Harness::builder().with_size(SIZE).build_eframe(move |cc| {
            theme::install(&cc.egui_ctx);
            let mut app = App::default();
            if let Some(f) = file {
                app.open(f);
            }
            app
        })
    }

    fn settle(h: &mut Harness<'static, App>, until: impl Fn(&App) -> bool) {
        for _ in 0..600 {
            h.step();
            if until(h.state()) {
                h.run_steps(2);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out: {}", h.state().error);
    }

    #[test]
    fn click_through_a_job() {
        let Some(path) = clip("click") else { return };
        let mut h = harness(Some(&path));
        h.run_steps(2);
        h.get_by_label("Get audio").click();
        h.run_steps(2);
        assert_eq!(h.state().spec.task, Task::Audio);
        // The tile and the big button share a name; the button comes first.
        h.get_all_by_label("Get audio").next().unwrap().click();
        settle(&mut h, |a| a.done.is_some());
        assert!(path.with_file_name("holiday-audio.m4a").is_file());
        h.get_by_label("Do something else").click();
        h.run_steps(2);
        assert!(h.state().done.is_none());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Writes a picture of each screen to the folder in DAB_SHOTS; needs a GPU.
    #[test]
    #[ignore]
    fn screenshots() {
        let out = PathBuf::from(std::env::var_os("DAB_SHOTS").expect("set DAB_SHOTS"));
        let path = clip("shots").expect("ffmpeg");
        let shot = |h: &mut Harness<'static, App>, name: &str| h.render().unwrap().save(out.join(name)).unwrap();
        let mut h = harness(None);
        h.run_steps(3);
        shot(&mut h, "1-welcome.png");
        let mut h = harness(Some(&path));
        settle(&mut h, |a| a.preview.is_some());
        shot(&mut h, "2-compress.png");
        h.get_by_label("Cut a clip").click();
        h.run_steps(3);
        shot(&mut h, "3-trim.png");
        h.get_by_label("Make smaller").click();
        h.run_steps(3);
        h.get_all_by_label("Make smaller").next().unwrap().click();
        h.run_steps(8);
        shot(&mut h, "4-working.png");
        settle(&mut h, |a| a.done.is_some());
        shot(&mut h, "5-done.png");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Records a whole job, frame by frame, for the website (see scripts/record.py).
    /// DAB_CLIP is the video to use and DAB_FRAMES the folder to write to.
    #[test]
    #[ignore]
    fn record() {
        let out = PathBuf::from(std::env::var_os("DAB_FRAMES").expect("set DAB_FRAMES"));
        let clip = PathBuf::from(std::env::var_os("DAB_CLIP").expect("set DAB_CLIP"));
        let mut h = Harness::builder()
            .with_size(SIZE)
            .with_pixels_per_point(1.5)
            .with_step_dt(1.0 / 30.0)
            .with_render_cursor(false)
            .build_eframe(|cc| {
                theme::install(&cc.egui_ctx);
                App::default()
            });
        h.run_steps(3);

        let mut log = String::new();
        let mut frames = 0;
        let mut at = egui::pos2(600.0, 690.0);
        // One frame: the picture, and where the pointer is in it.
        let mut frame = |h: &mut Harness<'static, App>, at: egui::Pos2, carrying: bool, chapter: u8| {
            h.step();
            h.render()
                .unwrap()
                .save(out.join(format!("raw-{frames:04}.png")))
                .unwrap();
            log += &format!("{},{},{},{}\n", at.x * 1.5, at.y * 1.5, u8::from(carrying), chapter);
            frames += 1;
            std::thread::sleep(Duration::from_millis(33));
        };
        macro_rules! glide {
            ($to:expr, $carry:expr, $chapter:expr) => {{
                let (from, to): (egui::Pos2, egui::Pos2) = (at, $to);
                for n in 1..=22 {
                    let t = n as f32 / 22.0;
                    at = from + (to - from) * (t * t * (3.0 - 2.0 * t));
                    h.hover_at(at);
                    frame(&mut h, at, $carry, $chapter);
                }
            }};
        }
        macro_rules! hold {
            ($count:expr, $chapter:expr) => {
                for _ in 0..$count {
                    frame(&mut h, at, false, $chapter);
                }
            };
        }
        macro_rules! click {
            ($to:expr, $chapter:expr) => {{
                glide!($to, false, $chapter);
                hold!(6, $chapter);
                h.drag_at(at);
                hold!(3, $chapter);
                h.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                hold!(8, $chapter);
            }};
        }

        hold!(20, 0);
        glide!(egui::pos2(330.0, 330.0), true, 0);
        for _ in 0..12 {
            frame(&mut h, at, true, 0);
        }
        h.state_mut().open(clip);
        for _ in 0..300 {
            hold!(1, 1);
            if h.state().preview.is_some() {
                break;
            }
        }
        hold!(25, 1);
        let to = h.get_by_label("480p").rect().center();
        click!(to, 1);
        let to = h.get_by_label("Smallest").rect().center();
        click!(to, 1);
        let to = h.get_all_by_label("Make smaller").next().unwrap().rect().center();
        click!(to, 2);
        for _ in 0..900 {
            if h.state().done.is_some() {
                break;
            }
            hold!(1, 2);
        }
        assert!(h.state().done.is_some(), "{}", h.state().error);
        hold!(20, 3);
        let to = h.get_by_label("Open file").rect().center();
        glide!(to, false, 3);
        hold!(45, 3);
        std::fs::write(out.join("pointer.csv"), log).unwrap();
    }
}
