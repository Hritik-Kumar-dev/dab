mod gui;
mod job;
mod theme;
mod tui;

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "dab - quick video and audio jobs, using smear and ffmpeg

  dab [FILE]                terminal app
  dab gui [FILE]            desktop window
  dab ACTION FILE [options] do one job and exit

Actions: compress, trim, audio, mp3, wav, convert, gif, thumb
Options: --start 1:30  --end 2:00       (trim, gif; --start for thumb)
         --height 720  --quality small|balanced|good   (compress)
         --to mp4|mkv                   (convert)

The result is saved next to the file. Nothing is overwritten.";

fn parse(args: &[String]) -> Result<job::Spec, String> {
    let task = job::Task::ALL
        .into_iter()
        .find(|t| t.id() == args[0])
        .ok_or("unknown action")?;
    let mut spec = job::Spec {
        task,
        ..job::Spec::default()
    };
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        if !a.starts_with("--") {
            if !spec.input.is_empty() {
                return Err(format!("one file at a time (also got {a})"));
            }
            spec.input = a.clone();
            continue;
        }
        let value = rest.next().ok_or(format!("{a} needs a value"))?;
        match a.as_str() {
            "--start" => spec.start = value.clone(),
            "--end" => spec.end = value.clone(),
            "--height" => {
                spec.height = Some(
                    value
                        .trim_end_matches('p')
                        .parse()
                        .ok()
                        .filter(|h| *h >= 2 && h % 2 == 0)
                        .ok_or("--height takes an even number, such as 720")?,
                )
            }
            "--quality" => {
                spec.quality = job::Quality::ALL
                    .into_iter()
                    .find(|q| q.id() == value)
                    .ok_or("--quality: small, balanced or good")?
            }
            "--to" => {
                spec.to = ["mp4", "mkv"]
                    .into_iter()
                    .find(|f| f == value)
                    .ok_or("--to: mp4 or mkv")?
            }
            _ => return Err(format!("unknown option {a}")),
        }
    }
    if spec.input.is_empty() {
        return Err("which file?".into());
    }
    Ok(spec)
}

fn once(spec: job::Spec) -> Result<(), String> {
    let info = job::probe(&job::clean_path(&spec.input))?;
    let mut running = job::start(job::plan(&spec, &info)?)?;
    loop {
        if let Some(result) = running.poll() {
            eprint!("\r\x1b[K");
            println!("{}", result?.summary());
            return Ok(());
        }
        if let Some(p) = running.fraction() {
            eprint!("\r{:3.0}%", p * 100.0);
            let _ = std::io::stderr().flush();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);
    let result = match first {
        Some("-h" | "--help" | "help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("gui") => gui::run(args.get(1).cloned()).map_err(|e| e.to_string()),
        Some(a) if job::Task::ALL.iter().any(|t| t.id() == a) => parse(&args).and_then(once),
        _ => tui::run(args.first().cloned()).map_err(|e| e.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dab: {e}");
            ExitCode::FAILURE
        }
    }
}
