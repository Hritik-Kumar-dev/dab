//! What both front ends share: read a file, pick the faster engine, run the job.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Compress,
    Trim,
    Audio,
    Mp3,
    Wav,
    Convert,
    Gif,
    Thumb,
}

impl Task {
    pub const ALL: [Task; 8] = [
        Task::Compress,
        Task::Trim,
        Task::Audio,
        Task::Mp3,
        Task::Wav,
        Task::Convert,
        Task::Gif,
        Task::Thumb,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Task::Compress => "compress",
            Task::Trim => "trim",
            Task::Audio => "audio",
            Task::Mp3 => "mp3",
            Task::Wav => "wav",
            Task::Convert => "convert",
            Task::Gif => "gif",
            Task::Thumb => "thumb",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Task::Compress => "Make smaller",
            Task::Trim => "Cut a clip",
            Task::Audio => "Get audio",
            Task::Mp3 => "Get MP3",
            Task::Wav => "Get WAV",
            Task::Convert => "Change format",
            Task::Gif => "Make GIF",
            Task::Thumb => "Save a frame",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Task::Compress => "Re-encode the video at a smaller size",
            Task::Trim => "Instant, no quality loss; cuts land on keyframes",
            Task::Audio => "Copy the sound out without re-encoding",
            Task::Mp3 => "Sound as MP3",
            Task::Wav => "Sound as uncompressed WAV",
            Task::Convert => "Switch MP4/MKV without re-encoding",
            Task::Gif => "Short animated GIF, 480 px wide",
            Task::Thumb => "One picture from the video",
        }
    }

    pub fn uses_start(self) -> bool {
        matches!(self, Task::Trim | Task::Gif | Task::Thumb)
    }
    pub fn uses_end(self) -> bool {
        matches!(self, Task::Trim | Task::Gif)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Small,
    Balanced,
    Good,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Small, Quality::Balanced, Quality::Good];
    pub fn id(self) -> &'static str {
        match self {
            Quality::Small => "small",
            Quality::Balanced => "balanced",
            Quality::Good => "good",
        }
    }
    fn crf(self) -> &'static str {
        match self {
            Quality::Small => "32",
            Quality::Balanced => "27",
            Quality::Good => "22",
        }
    }
}

/// `None` keeps the source height.
pub const HEIGHTS: [Option<u32>; 4] = [None, Some(1080), Some(720), Some(480)];

#[derive(Clone, Debug)]
pub struct Spec {
    pub task: Task,
    pub input: String,
    pub start: String,
    pub end: String,
    pub height: Option<u32>,
    pub quality: Quality,
    pub to: &'static str,
}

impl Default for Spec {
    fn default() -> Self {
        Spec {
            task: Task::Compress,
            input: String::new(),
            start: String::new(),
            end: String::new(),
            height: None,
            quality: Quality::Balanced,
            to: "mp4",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub duration: f64,
    pub video: Option<String>,
    pub audio: Option<String>,
    pub width: u32,
    pub height: u32,
    pub streams: usize,
}

#[derive(Debug)]
pub struct Plan {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub output: PathBuf,
    pub smear: bool,
    /// Seconds of media the job covers, for the progress bar.
    pub span: f64,
}

/// A command that opens no console window of its own on Windows.
fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    }
    c
}

fn find(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(env) {
        return Some(p.into());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    // An app started from the Finder or a menu gets a short PATH, so look in the usual places too.
    let home = std::env::home_dir().map(|h| h.join(".local/bin"));
    let usual = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&path)
        .chain(home)
        .chain(usual)
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

fn smear() -> Option<PathBuf> {
    find("DAB_SMEAR", "smear")
}

/// Turns what a terminal pastes on drag and drop into a plain path.
pub fn clean_path(s: &str) -> PathBuf {
    let mut s = s.trim().to_string();
    if s.len() >= 2 && (s.starts_with('\'') && s.ends_with('\'') || s.starts_with('"') && s.ends_with('"')) {
        s = s[1..s.len() - 1].replace("'\\''", "'");
    } else if cfg!(unix) && !Path::new(&s).exists() {
        s = s.replace("\\ ", " ");
    }
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(home) = std::env::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(s)
}

pub fn probe(input: &Path) -> Result<Info, String> {
    if !input.is_file() {
        return Err(format!("No such file: {}", input.display()));
    }
    let probe = find("DAB_SMEAR_PROBE", "smear-probe")
        .or_else(|| find("DAB_FFPROBE", "ffprobe"))
        .ok_or("Install ffmpeg (ffprobe was not found)")?;
    let out = command(probe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height",
        ])
        .args(["-of", "default=nw=1"])
        .arg(std::path::absolute(input).map_err(|e| e.to_string())?)
        .output()
        .map_err(|e| format!("Could not read the file: {e}"))?;
    if !out.status.success() {
        return Err("This does not look like a media file".into());
    }
    Ok(parse_info(&String::from_utf8_lossy(&out.stdout)))
}

fn parse_info(text: &str) -> Info {
    let mut info = Info::default();
    let mut stream: HashMap<&str, &str> = HashMap::new();
    let flush = |s: &mut HashMap<&str, &str>, info: &mut Info| {
        let name = s.get("codec_name").map(|v| v.to_string());
        match s.get("codec_type") {
            // Cover art shows up as a still video stream; it is not a video.
            Some(&"video") if info.video.is_none() && !matches!(name.as_deref(), Some("mjpeg" | "png")) => {
                info.video = name;
                info.width = s.get("width").and_then(|v| v.parse().ok()).unwrap_or(0);
                info.height = s.get("height").and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            Some(&"audio") if info.audio.is_none() => info.audio = name,
            _ => {}
        }
        if s.contains_key("codec_type") {
            info.streams += 1;
        }
        s.clear();
    };
    for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
        if key == "duration" {
            info.duration = value.parse().unwrap_or(0.0);
            continue;
        }
        if stream.contains_key(key) {
            flush(&mut stream, &mut info);
        }
        stream.insert(key, value);
    }
    flush(&mut stream, &mut info);
    info
}

/// Reads "90", "1:30" or "1:02:03.5" as seconds.
pub fn parse_time(s: &str) -> Result<Option<f64>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let bad = || format!("\"{s}\" is not a time (try 90 or 1:30)");
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return Err(bad());
    }
    let mut total = 0.0;
    for p in parts {
        let n: f64 = p.parse().map_err(|_| bad())?;
        if !n.is_finite() || n < 0.0 {
            return Err(bad());
        }
        total = total * 60.0 + n;
    }
    Ok(Some(total))
}

/// A name next to the input that does not exist yet, so nothing is overwritten.
fn free_name(input: &Path, suffix: &str, ext: &str) -> PathBuf {
    let dir = input.parent().unwrap_or(Path::new("."));
    // ffmpeg reads % in an image name as a number pattern.
    let stem = input
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace('%', "_");
    let mut n = 1;
    loop {
        let extra = if n == 1 { String::new() } else { format!("-{n}") };
        let p = dir.join(format!("{stem}-{suffix}{extra}.{ext}"));
        if p.symlink_metadata().is_err() {
            return p;
        }
        n += 1;
    }
}

pub fn plan(spec: &Spec, info: &Info) -> Result<Plan, String> {
    let input = std::path::absolute(clean_path(&spec.input)).map_err(|e| e.to_string())?;
    let task = spec.task;
    let needs_video = matches!(task, Task::Compress | Task::Gif | Task::Thumb);
    if needs_video && info.video.is_none() {
        return Err("This file has no video".into());
    }
    if matches!(task, Task::Audio | Task::Mp3 | Task::Wav) && info.audio.is_none() {
        return Err("This file has no sound".into());
    }

    let start = if task.uses_start() {
        parse_time(&spec.start)?
    } else {
        None
    };
    let end = if task.uses_end() { parse_time(&spec.end)? } else { None };
    let from = start.unwrap_or(0.0);
    if info.duration > 0.0 && from >= info.duration {
        return Err("The start is past the end of the file".into());
    }
    if end.is_some_and(|e| e <= from) {
        return Err("The end must be after the start".into());
    }
    if task == Task::Trim && start.is_none() && end.is_none() {
        return Err("Give a start or an end time".into());
    }
    let span = (end
        .unwrap_or(info.duration)
        .min(if info.duration > 0.0 { info.duration } else { f64::MAX })
        - from)
        .max(0.0);

    let same_ext = input
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "mp4".into());
    let audio = info.audio.as_deref().unwrap_or("");
    let (suffix, ext): (&str, &str) = match task {
        Task::Compress => ("small", "mp4"),
        Task::Trim => ("clip", &same_ext),
        Task::Audio => (
            "audio",
            match audio {
                "aac" | "alac" => "m4a",
                "mp3" => "mp3",
                "opus" => "opus",
                "vorbis" => "ogg",
                "flac" => "flac",
                _ => "mka",
            },
        ),
        Task::Mp3 => ("audio", "mp3"),
        Task::Wav => ("audio", "wav"),
        Task::Convert => ("converted", spec.to),
        Task::Gif => ("anim", "gif"),
        Task::Thumb => ("frame", "jpg"),
    };
    let output = free_name(&input, suffix, ext);

    // Measured: smear is far quicker at copying and single frames, ffmpeg at
    // H.264 and GIF, and smear hands MP3 to ffmpeg anyway.
    let smear = if matches!(task, Task::Compress | Task::Gif | Task::Mp3) {
        None
    } else {
        smear()
    };
    let use_smear = smear.is_some();
    let program = match smear {
        Some(p) => p.into_os_string(),
        None => find("DAB_FFMPEG", "ffmpeg")
            .ok_or("Install ffmpeg first")?
            .into_os_string(),
    };

    let mut args: Vec<OsString> = vec!["-nostdin".into(), "-n".into()];
    let mut add = |a: &[&str]| args.extend(a.iter().map(OsString::from));
    if !use_smear {
        add(&["-v", "error", "-nostats", "-progress", "pipe:1"]);
    }
    if let Some(s) = start {
        add(&["-ss", &s.to_string()]);
    }
    // The GIF palette reads its whole input, so the length has to limit the input, not the output.
    if let Some(e) = end.filter(|_| task == Task::Gif) {
        args.extend(["-t".into(), (e - from).to_string().into()]);
    }
    args.push("-i".into());
    args.push(input.clone().into_os_string());
    let mut add = |a: &[&str]| args.extend(a.iter().map(OsString::from));
    if let Some(e) = end.filter(|_| task != Task::Gif) {
        add(&["-t", &(e - from).to_string()]);
    }
    // By default only one track of each kind is kept; keep them all when copying.
    let all_tracks = info.streams > usize::from(info.video.is_some()) + usize::from(info.audio.is_some());
    match task {
        Task::Compress => {
            let scale = match spec.height {
                Some(h) if h < info.height => format!("scale=-2:{h}"),
                _ => "scale=trunc(iw/2)*2:trunc(ih/2)*2".into(),
            };
            add(&[
                "-vf",
                &scale,
                "-c:v",
                "libx264",
                "-crf",
                spec.quality.crf(),
                "-pix_fmt",
                "yuv420p",
            ]);
            add(if audio == "aac" {
                &["-c:a", "copy"]
            } else {
                &["-c:a", "aac", "-b:a", "128k"]
            });
            add(&["-movflags", "+faststart"]);
        }
        Task::Trim | Task::Convert => {
            if all_tracks {
                add(&["-map", "0:v?", "-map", "0:a?"]);
            }
            add(&["-c", "copy"]);
        }
        Task::Audio => add(&["-vn", "-c:a", "copy"]),
        Task::Mp3 => add(&["-vn", "-b:a", "192k"]),
        Task::Wav => add(&["-vn"]),
        Task::Gif => add(&[
            "-vf",
            "fps=12,scale=min(480\\,iw):-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
        ]),
        Task::Thumb => add(&["-frames:v", "1", "-q:v", "2"]),
    }
    args.push(output.clone().into_os_string());
    Ok(Plan {
        program,
        args,
        output,
        smear: use_smear,
        span,
    })
}

#[derive(Debug)]
pub struct Done {
    pub output: PathBuf,
    pub seconds: f64,
    pub bytes: u64,
    pub engine: &'static str,
}

pub struct Running {
    child: Child,
    started: Instant,
    output: PathBuf,
    smear: bool,
    span: f64,
    progress: mpsc::Receiver<f64>,
    errors: Option<thread::JoinHandle<String>>,
    fraction: Option<f64>,
    finished: bool,
}

pub fn start(plan: Plan) -> Result<Running, String> {
    let mut command = command(&plan.program);
    // smear hands some jobs to ffmpeg, which may not be on its PATH.
    if plan.smear
        && std::env::var_os("SMEAR_FFMPEG").is_none()
        && let Some(ffmpeg) = find("DAB_FFMPEG", "ffmpeg")
    {
        command.env("SMEAR_FFMPEG", ffmpeg);
    }
    // Its own group, so that cancelling also stops the helpers it starts.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .args(&plan.args)
        .env("SMEAR_SAY", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start: {e}"))?;
    let (send, progress) = mpsc::channel();
    let out = BufReader::new(child.stdout.take().expect("piped"));
    thread::spawn(move || {
        for line in out.lines().map_while(Result::ok) {
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                let _ = send.send(us / 1e6);
            }
        }
    });
    let mut err = child.stderr.take().expect("piped");
    let errors = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = err.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    Ok(Running {
        child,
        started: Instant::now(),
        output: plan.output,
        smear: plan.smear,
        span: plan.span,
        progress,
        errors: Some(errors),
        fraction: None,
        finished: false,
    })
}

impl Running {
    /// Known only for ffmpeg jobs; smear does not report progress.
    pub fn fraction(&self) -> Option<f64> {
        self.fraction
    }
    pub fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn poll(&mut self) -> Option<Result<Done, String>> {
        while let Ok(t) = self.progress.try_recv() {
            if self.span > 0.0 {
                self.fraction = Some((t / self.span).clamp(0.0, 1.0));
            }
        }
        let status = match self.child.try_wait() {
            Ok(None) => return None,
            Ok(Some(s)) => s,
            Err(e) => return Some(Err(e.to_string())),
        };
        self.finished = true;
        let seconds = self.elapsed();
        let log = self.errors.take().and_then(|h| h.join().ok()).unwrap_or_default();
        let bytes = self.output.metadata().map(|m| m.len()).unwrap_or(0);
        if !status.success() || bytes == 0 {
            let _ = std::fs::remove_file(&self.output);
            let why = log
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("no output was written");
            return Some(Err(format!("Failed: {why}")));
        }
        let engine = if self.smear && log.contains("smear: done by smear") {
            "smear"
        } else {
            "ffmpeg"
        };
        Some(Ok(Done {
            output: self.output.clone(),
            seconds,
            bytes,
            engine,
        }))
    }

    /// Stops the job and removes the half-written file.
    pub fn cancel(&mut self) {
        if self.finished {
            return;
        }
        // SAFETY: the child is not yet reaped, so its group id is still ours.
        #[cfg(unix)]
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL)
        };
        // smear does not run on Windows, and ffmpeg starts no helpers.
        #[cfg(not(unix))]
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.output);
        self.finished = true;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.2} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{:.0} KB", b as f64 / 1024.0),
    }
}

impl Done {
    pub fn summary(&self) -> String {
        format!(
            "{} ({}) in {:.2}s with {}",
            self.output.display(),
            human(self.bytes),
            self.seconds,
            self.engine
        )
    }
}

/// Size of the preview picture, in pixels.
pub const PREVIEW: [usize; 2] = [256, 144];

/// One frame of the video as RGBA, for a preview.
pub fn preview(input: &Path, duration: f64) -> Option<Vec<u8>> {
    let [w, h] = PREVIEW;
    let filter = format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}");
    let out = command(find("DAB_FFMPEG", "ffmpeg")?)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &(duration * 0.1).max(0.0).to_string(),
            "-i",
        ])
        .arg(std::path::absolute(input).ok()?)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (out.stdout.len() == w * h * 4).then_some(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(mut job: Running) -> Result<Done, String> {
        loop {
            if let Some(result) = job.poll() {
                return result;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Every action on a real file, then a cancel. Skipped without ffmpeg, except on CI.
    #[test]
    fn runs_every_action() {
        let dir = std::env::temp_dir().join(format!("dab run {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("it's 100%.mp4");
        let made = find("DAB_FFMPEG", "ffmpeg").is_some_and(|ffmpeg| {
            command(ffmpeg)
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x360:rate=30",
                    "-f",
                    "lavfi",
                ])
                .args(["-i", "sine", "-t", "4", "-pix_fmt", "yuv420p", "-c:a", "aac"])
                .arg(&input)
                .status()
                .is_ok_and(|s| s.success())
        });
        if !made {
            assert!(std::env::var_os("CI").is_none(), "CI needs ffmpeg");
            return;
        }
        let info = probe(&input).unwrap();
        let spec = Spec {
            input: input.to_string_lossy().into_owned(),
            start: "1".into(),
            end: "3".into(),
            ..Spec::default()
        };
        for task in Task::ALL {
            let plan = plan(&Spec { task, ..spec.clone() }, &info).unwrap();
            let done = start(plan)
                .and_then(wait)
                .unwrap_or_else(|e| panic!("{}: {e}", task.id()));
            assert!(done.bytes > 0, "{}", task.id());
        }
        assert_eq!(
            preview(&input, info.duration).map(|p| p.len()),
            Some(PREVIEW[0] * PREVIEW[1] * 4)
        );
        let plan = plan(
            &Spec {
                task: Task::Compress,
                ..spec
            },
            &info,
        )
        .unwrap();
        let output = plan.output.clone();
        start(plan).unwrap().cancel();
        assert!(!output.exists(), "cancel leaves nothing behind");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("90"), Ok(Some(90.0)));
        assert_eq!(parse_time("1:30"), Ok(Some(90.0)));
        assert_eq!(parse_time("1:00:01.5"), Ok(Some(3601.5)));
        assert_eq!(parse_time(" "), Ok(None));
        for bad in ["x", "-1", "inf", "1:2:3:4", "1:"] {
            assert!(parse_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_probe_output() {
        let i = parse_info(
            "codec_name=h264\ncodec_type=video\nwidth=1920\nheight=1080\ncodec_name=aac\ncodec_type=audio\nduration=60.0\n",
        );
        assert_eq!(
            (i.video.as_deref(), i.audio.as_deref(), i.height, i.streams),
            (Some("h264"), Some("aac"), 1080, 2)
        );
        let song = parse_info("codec_name=mp3\ncodec_type=audio\ncodec_name=mjpeg\ncodec_type=video\nduration=3\n");
        assert_eq!(song.video, None);
    }

    #[test]
    fn never_reuses_a_name() {
        let dir = std::env::temp_dir().join(format!("dab-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a_-clip.mp4"), "").unwrap();
        assert_eq!(free_name(&dir.join("a%.mp4"), "clip", "mp4"), dir.join("a_-clip-2.mp4"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_bad_ranges() {
        let info = Info {
            duration: 10.0,
            video: Some("h264".into()),
            ..Info::default()
        };
        let spec = |start: &str, end: &str| Spec {
            task: Task::Trim,
            input: "a.mp4".into(),
            start: start.into(),
            end: end.into(),
            ..Spec::default()
        };
        for (s, e) in [("", ""), ("5", "5"), ("11", "")] {
            assert!(plan(&spec(s, e), &info).is_err(), "{s}..{e}");
        }
    }
}
