//! The terminal app.

use std::path::PathBuf;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Gauge, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::job::{self, HEIGHTS, Quality, Running, Spec, Task};

#[derive(Clone, Copy, PartialEq)]
enum Row {
    File,
    Action,
    Start,
    End,
    Height,
    Quality,
    Format,
}

struct App {
    spec: Spec,
    row: Row,
    running: Option<Running>,
    message: Result<String, String>,
}

fn rows(task: Task) -> Vec<Row> {
    let mut r = vec![Row::File, Row::Action];
    if task.uses_start() {
        r.push(Row::Start);
    }
    if task.uses_end() {
        r.push(Row::End);
    }
    match task {
        Task::Compress => r.extend([Row::Height, Row::Quality]),
        Task::Convert => r.push(Row::Format),
        _ => {}
    }
    r
}

/// Completes a path as a shell does, up to where the names differ.
fn complete(typed: &str) -> Option<String> {
    let cut = typed.rfind('/').map(|i| i + 1).unwrap_or(0);
    let (dir, part) = typed.split_at(cut);
    let folder = if dir.is_empty() {
        PathBuf::from(".")
    } else {
        job::clean_path(dir)
    };
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let slash = if e.path().is_dir() { "/" } else { "" };
            (name.starts_with(part) && (!name.starts_with('.') || part.starts_with('.'))).then(|| name + slash)
        })
        .collect();
    names.sort();
    let mut common = names.first()?.clone();
    for n in &names {
        let same = common
            .chars()
            .zip(n.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        common.truncate(same);
    }
    Some(format!("{dir}{common}"))
}

fn cycle<T: Copy + PartialEq>(all: &[T], now: T, step: isize) -> T {
    let i = all.iter().position(|x| *x == now).unwrap_or(0) as isize;
    all[(i + step).rem_euclid(all.len() as isize) as usize]
}

impl App {
    fn text(&mut self) -> Option<&mut String> {
        match self.row {
            Row::File => Some(&mut self.spec.input),
            Row::Start => Some(&mut self.spec.start),
            Row::End => Some(&mut self.spec.end),
            _ => None,
        }
    }

    fn run(&mut self) {
        let path = job::clean_path(&self.spec.input);
        let started = job::probe(&path)
            .and_then(|info| job::plan(&self.spec, &info))
            .and_then(job::start);
        match started {
            Ok(r) => {
                self.running = Some(r);
                self.message = Ok(String::new());
            }
            Err(e) => self.message = Err(e),
        }
    }

    /// Returns false to quit.
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> bool {
        if mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
            return false;
        }
        if self.running.is_some() {
            if code == KeyCode::Esc {
                self.running = None; // dropping it cancels
                self.message = Err("Cancelled".into());
            }
            return true;
        }
        let rows = rows(self.spec.task);
        let step = match code {
            KeyCode::Left => -1,
            KeyCode::Right => 1,
            _ => 0,
        };
        match code {
            KeyCode::Esc => return false,
            KeyCode::Enter => self.run(),
            KeyCode::Up | KeyCode::BackTab => self.row = cycle(&rows, self.row, -1),
            KeyCode::Down => self.row = cycle(&rows, self.row, 1),
            KeyCode::Tab => match (self.row == Row::File).then(|| complete(&self.spec.input)).flatten() {
                Some(c) if c != self.spec.input => self.spec.input = c,
                _ => self.row = cycle(&rows, self.row, 1),
            },
            KeyCode::Left | KeyCode::Right => match self.row {
                Row::Action => self.spec.task = cycle(&Task::ALL, self.spec.task, step),
                Row::Height => self.spec.height = cycle(&HEIGHTS, self.spec.height, step),
                Row::Quality => self.spec.quality = cycle(&Quality::ALL, self.spec.quality, step),
                Row::Format => self.spec.to = cycle(&["mp4", "mkv"], self.spec.to, step),
                _ => {}
            },
            KeyCode::Backspace => {
                if let Some(t) = self.text() {
                    t.pop();
                }
            }
            KeyCode::Char('u') if mods.contains(KeyModifiers::CONTROL) => {
                if let Some(t) = self.text() {
                    t.clear();
                }
            }
            KeyCode::Char(c) => {
                if let Some(t) = self.text() {
                    t.push(c);
                }
            }
            _ => {}
        }
        true
    }

    fn draw(&self, f: &mut Frame) {
        let [body, status, help] =
            Layout::vertical([Constraint::Min(9), Constraint::Length(4), Constraint::Length(1)]).areas(f.area());
        let lines: Vec<Line> = rows(self.spec.task)
            .into_iter()
            .map(|row| {
                let on = row == self.row;
                let (name, value) = match row {
                    Row::File if self.spec.input.is_empty() => ("File", "drop a file here, or type a path".into()),
                    Row::File => ("File", self.spec.input.clone()),
                    Row::Action => ("Do", format!("‹ {} ›", self.spec.task.label())),
                    Row::Start => ("Start", self.spec.start.clone()),
                    Row::End => ("End", self.spec.end.clone()),
                    Row::Height => (
                        "Height",
                        format!("‹ {} ›", self.spec.height.map_or("same".into(), |h| format!("{h}p"))),
                    ),
                    Row::Quality => ("Quality", format!("‹ {} ›", self.spec.quality.id())),
                    Row::Format => ("To", format!("‹ {} ›", self.spec.to)),
                };
                let mut style = Style::new();
                if on {
                    style = style.fg(Color::Green).add_modifier(Modifier::BOLD);
                }
                let cursor = if on && matches!(row, Row::File | Row::Start | Row::End) {
                    "▏"
                } else {
                    ""
                };
                let value_style = if row == Row::File && self.spec.input.is_empty() {
                    style.add_modifier(Modifier::DIM)
                } else {
                    style
                };
                Line::from(vec![
                    Span::styled(format!("{} {name:<9}", if on { "▶" } else { " " }), style),
                    Span::styled(value, value_style),
                    Span::styled(cursor, style),
                ])
            })
            .chain([
                Line::raw(""),
                Line::styled(
                    format!("  {}", self.spec.task.about()),
                    Style::new().add_modifier(Modifier::DIM),
                ),
            ])
            .collect();
        f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" dab ")), body);

        match &self.running {
            Some(r) => {
                let label = match r.fraction() {
                    Some(p) => format!("{:.0}%  {:.0}s", p * 100.0, r.elapsed()),
                    None => format!("working  {:.0}s", r.elapsed()),
                };
                let gauge = Gauge::default()
                    .block(Block::bordered())
                    .gauge_style(Style::new().fg(Color::Green))
                    .ratio(r.fraction().unwrap_or(0.0))
                    .label(label);
                f.render_widget(gauge, status);
            }
            None => {
                let (text, color) = match &self.message {
                    Ok(m) => (m, Color::Green),
                    Err(m) => (m, Color::Red),
                };
                let p = Paragraph::new(text.as_str())
                    .style(Style::new().fg(color))
                    .wrap(Wrap { trim: false })
                    .block(Block::bordered());
                f.render_widget(p, status);
            }
        }
        let keys = if self.running.is_some() {
            "esc cancel"
        } else {
            "↑↓ move   ←→ change   tab complete path   enter run   ctrl+u clear   esc quit"
        };
        f.render_widget(
            Paragraph::new(keys).style(Style::new().add_modifier(Modifier::DIM)),
            help,
        );
    }
}

fn main_loop(term: &mut DefaultTerminal, app: &mut App) -> std::io::Result<()> {
    loop {
        if let Some(result) = app.running.as_mut().and_then(Running::poll) {
            app.running = None;
            app.message = result.map(|d| format!("Saved {}", d.summary()));
        }
        term.draw(|f| app.draw(f))?;
        if !event::poll(Duration::from_millis(if app.running.is_some() { 50 } else { 500 }))? {
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                if !app.key(k.code, k.modifiers) {
                    return Ok(());
                }
            }
            // Dropping a file on a terminal pastes its path.
            Event::Paste(s) if app.running.is_none() => {
                if matches!(app.row, Row::Start | Row::End) {
                    if let Some(t) = app.text() {
                        t.push_str(s.trim());
                    }
                } else {
                    app.spec.input = s.trim().to_string();
                    app.row = Row::Action;
                }
            }
            _ => {}
        }
    }
}

pub fn run(input: Option<String>) -> std::io::Result<()> {
    let mut app = App {
        spec: Spec::default(),
        row: Row::File,
        running: None,
        message: Ok("Ready".into()),
    };
    if let Some(i) = input {
        app.spec.input = i;
        app.row = Row::Action;
    }
    let mut term = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableBracketedPaste);
    let result = main_loop(&mut term, &mut app);
    let _ = execute!(std::io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}
