//! The terminal app.

use std::path::PathBuf;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event, KeyCode,
    KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Gauge, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::job::{self, HEIGHTS, Quality, Running, Spec, Task};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    File,
    Action,
    Start,
    End,
    Height,
    Quality,
    Format,
}

/// What a click on a part of the screen means.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Focus(Row),
    /// The nth choice of a row.
    Pick(Row, usize),
    /// The Run button, or Cancel while a job runs.
    Button,
}

struct App {
    spec: Spec,
    row: Row,
    running: Option<Running>,
    message: Result<String, String>,
    /// Where the clickable things were last drawn.
    hits: Vec<(Rect, Hit)>,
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
    let cut = typed.rfind(std::path::is_separator).map(|i| i + 1).unwrap_or(0);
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
                self.cancel();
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

    /// The choices of a row and which of them is on.
    fn choices(&self, row: Row) -> (Vec<String>, usize) {
        let at = |found: Option<usize>| found.unwrap_or(0);
        match row {
            Row::Action => (
                Task::ALL.iter().map(|t| t.label().to_string()).collect(),
                at(Task::ALL.iter().position(|t| *t == self.spec.task)),
            ),
            Row::Height => (
                HEIGHTS
                    .iter()
                    .map(|h| h.map_or("Original".into(), |h| format!("{h}p")))
                    .collect(),
                at(HEIGHTS.iter().position(|h| *h == self.spec.height)),
            ),
            Row::Quality => (
                Quality::ALL.iter().map(|q| q.id().to_string()).collect(),
                at(Quality::ALL.iter().position(|q| *q == self.spec.quality)),
            ),
            Row::Format => (vec!["mp4".into(), "mkv".into()], usize::from(self.spec.to == "mkv")),
            _ => (Vec::new(), 0),
        }
    }

    fn pick(&mut self, row: Row, n: usize) {
        match row {
            Row::Action => self.spec.task = Task::ALL[n],
            Row::Height => self.spec.height = HEIGHTS[n],
            Row::Quality => self.spec.quality = Quality::ALL[n],
            Row::Format => self.spec.to = ["mp4", "mkv"][n],
            _ => {}
        }
    }

    fn click(&mut self, x: u16, y: u16) {
        let Some(&(_, hit)) = self.hits.iter().find(|(r, _)| r.contains(Position::new(x, y))) else {
            return;
        };
        match hit {
            Hit::Button if self.running.is_some() => self.cancel(),
            Hit::Button => self.run(),
            _ if self.running.is_some() => {}
            Hit::Focus(row) => self.row = row,
            Hit::Pick(row, n) => {
                self.row = row;
                self.pick(row, n);
            }
        }
    }

    fn cancel(&mut self) {
        self.running = None; // dropping it cancels
        self.message = Err("Cancelled".into());
    }

    fn draw(&mut self, f: &mut Frame) {
        let [body, status, help] =
            Layout::vertical([Constraint::Min(14), Constraint::Length(4), Constraint::Length(1)]).areas(f.area());
        f.render_widget(Block::bordered().title(" dab "), body);
        self.hits.clear();
        let inner = body.inner(Margin::new(1, 1));
        let dim = Style::new().add_modifier(Modifier::DIM);
        let button = Style::new()
            .fg(Color::Black)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD);
        let mut y = inner.y;
        // One line of text, cut off at the edge of the box.
        let put = |f: &mut Frame, x: u16, y: u16, text: Line| {
            let area = Rect::new(x, y, (text.width() as u16).min(inner.right().saturating_sub(x)), 1);
            let area = area.intersection(inner);
            f.render_widget(text, area);
            area
        };
        for row in rows(self.spec.task) {
            let on = row == self.row;
            let style = if on {
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            let name = match row {
                Row::File => "File",
                Row::Action => "Do",
                Row::Start => "Start",
                Row::End => "End",
                Row::Height => "Size",
                Row::Quality => "Quality",
                Row::Format => "To",
            };
            let label = format!("{} {name:<9}", if on { "▶" } else { " " });
            put(f, inner.x, y, Line::styled(label, style));
            let left = inner.x + 12;
            let (choices, chosen) = self.choices(row);
            if choices.is_empty() {
                let (value, look) = match row {
                    Row::File if self.spec.input.is_empty() => ("drop a file here, or type a path".to_string(), dim),
                    Row::File => (self.spec.input.clone(), style),
                    Row::Start => (self.spec.start.clone(), style),
                    _ => (self.spec.end.clone(), style),
                };
                let cursor = if on { "▏" } else { "" };
                put(
                    f,
                    left,
                    y,
                    Line::from(vec![Span::styled(value, look), Span::styled(cursor, style)]),
                );
                let whole = Rect::new(inner.x, y, inner.width, 1).intersection(inner);
                self.hits.push((whole, Hit::Focus(row)));
                y += 2;
                continue;
            }
            // Chips that wrap onto the next line when the terminal is narrow.
            let mut x = left;
            for (n, choice) in choices.iter().enumerate() {
                let text = format!(" {choice} ");
                let width = text.chars().count() as u16;
                if x > left && x + width > inner.right() {
                    x = left;
                    y += 1;
                }
                let look = if n == chosen {
                    button
                } else {
                    Style::new().bg(Color::DarkGray).fg(Color::White)
                };
                let area = put(f, x, y, Line::styled(text, look));
                self.hits.push((area, Hit::Pick(row, n)));
                x += width + 1;
            }
            y += 2;
        }
        put(f, inner.x + 2, y, Line::styled(self.spec.task.about(), dim));
        y += 2;
        let text = if self.running.is_some() {
            "   ■ Cancel   "
        } else {
            "   ▶ Run   "
        };
        let area = put(f, inner.x + 2, y, Line::styled(text, button));
        self.hits.push((area, Hit::Button));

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
            "click or ↑↓ ←→   tab complete path   enter run   ctrl+u clear   esc quit"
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
            // Only the name: a long folder would push the rest out of sight.
            app.message = result.map(|d| {
                let name = d.output.file_name().unwrap_or_default().to_string_lossy();
                format!(
                    "✓ All done! Saved {name} ({}) next to your file, in {:.2}s with {}",
                    job::human(d.bytes),
                    d.seconds,
                    d.engine
                )
            });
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
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => app.click(m.column, m.row),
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
        hits: Vec::new(),
    };
    if let Some(i) = input {
        app.spec.input = i;
        app.row = Row::Action;
    }
    let mut term = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableBracketedPaste, EnableMouseCapture);
    let result = main_loop(&mut term, &mut app);
    let _ = execute!(std::io::stdout(), DisableBracketedPaste, DisableMouseCapture);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn clicks_pick_what_is_drawn() {
        for width in [60, 120] {
            let mut app = App {
                spec: Spec::default(),
                row: Row::File,
                running: None,
                message: Ok(String::new()),
                hits: Vec::new(),
            };
            let mut term = Terminal::new(TestBackend::new(width, 28)).unwrap();
            let mut click = |app: &mut App, want: Hit| {
                term.draw(|f| app.draw(f)).unwrap();
                let (area, _) = *app.hits.iter().find(|(_, h)| *h == want).expect("drawn");
                app.click(area.x + 1, area.y);
            };
            click(&mut app, Hit::Pick(Row::Action, 7));
            assert_eq!(app.spec.task, Task::Thumb);
            click(&mut app, Hit::Pick(Row::Action, 0));
            click(&mut app, Hit::Pick(Row::Quality, 2));
            assert_eq!(app.spec.quality, Quality::Good);
            click(&mut app, Hit::Button);
            assert!(app.message.is_err(), "no file yet");
        }
    }
}
