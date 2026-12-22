//! `anax tui`: a terminal dashboard over the engine daemon.
//!
//! The screen model (`Dashboard`) is pure and unit tested; only `run` and
//! `draw` touch the terminal. Keys: q quit, tab/1-4 view, j/k scroll, r refresh.

use crate::config;
use crate::engine;
use crate::engine::state::EngineConfig;
use anax_core::json::Json;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::mpsc;

const TABS: [&str; 4] = ["Status", "Image", "Events", "Logs"];
const HELP: &str = "q quit · tab/1-4 view · j/k scroll · r refresh";

/// Everything the dashboard shows, independent of the terminal.
#[derive(Debug, Default)]
pub struct Dashboard {
    pub tab: usize,
    pub scroll: usize,
    pub status: Vec<String>,
    pub image: Vec<String>,
    pub events: Vec<String>,
    pub logs: Vec<String>,
    pub message: String,
    /// Set by `r`; the loop clears it after refreshing.
    pub refresh: bool,
}

impl Dashboard {
    pub fn body(&self) -> &[String] {
        match self.tab {
            1 => &self.image,
            2 => &self.events,
            3 => &self.logs,
            _ => &self.status,
        }
    }

    /// One screen of exactly `height` lines, each at most `width` columns.
    pub fn screen(&self, width: usize, height: usize) -> Vec<String> {
        let mut lines = vec![
            format!("Anax {}", env!("CARGO_PKG_VERSION")),
            TABS.iter()
                .enumerate()
                .map(|(i, t)| {
                    if i == self.tab {
                        format!("[{t}]")
                    } else {
                        format!(" {t} ")
                    }
                })
                .collect::<Vec<_>>()
                .join(" "),
            String::new(),
        ];
        let message_rows = usize::from(!self.message.is_empty());
        let visible = height.saturating_sub(lines.len() + 1 + message_rows);
        for line in self.body().iter().skip(self.scroll).take(visible) {
            lines.push(line.clone());
        }
        while lines.len() + 1 + message_rows < height {
            lines.push(String::new());
        }
        if message_rows == 1 {
            lines.push(self.message.clone());
        }
        lines.push(HELP.to_string());
        lines.truncate(height);
        lines.into_iter().map(|l| clip(&l, width)).collect()
    }

    /// Apply one key. Returns false to quit.
    pub fn handle_key(&mut self, code: crossterm::event::KeyCode) -> bool {
        use crossterm::event::KeyCode;
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return false,
            KeyCode::Tab | KeyCode::Right => {
                self.tab = (self.tab + 1) % TABS.len();
                self.scroll = 0;
            }
            KeyCode::BackTab | KeyCode::Left => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len();
                self.scroll = 0;
            }
            KeyCode::Char(c @ '1'..='4') => {
                self.tab = c as usize - '1' as usize;
                self.scroll = 0;
            }
            KeyCode::Char('j') | KeyCode::Down => self.scroll += 1,
            KeyCode::Char('k') | KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Char('r') => self.refresh = true,
            _ => {}
        }
        true
    }

    pub fn push_event(&mut self, line: String) {
        self.events.push(line);
        if self.events.len() > 500 {
            self.events.remove(0);
        }
    }
}

fn clip(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

/// Re-read every view from the engine and the filesystem.
pub fn refresh(dashboard: &mut Dashboard, engine: &EngineConfig) {
    dashboard.status = status_lines(engine);
    dashboard.image = image_lines(engine);
    dashboard.logs = log_lines(200);
    dashboard.refresh = false;
}

fn status_lines(engine: &EngineConfig) -> Vec<String> {
    let mut out = vec![
        format!("socket    {}", engine.socket.display()),
        format!("workspace {}", engine.workspace.display()),
        format!(
            "budget    {} MiB total, {} MiB reserve",
            engine.vram_mib, engine.reserve_mib
        ),
        format!("config    {}", config::config_path().display()),
        format!("log       {}", config::log_path().display()),
    ];
    match engine::request(&engine.socket, "GET", "/api/health", &Json::Null) {
        Ok(health) => {
            out.push("engine    running".to_string());
            for (label, key) in [
                ("version", "version"),
                ("image", "imageLoaded"),
                ("env", "envRunning"),
            ] {
                let value = health
                    .get(key)
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into());
                out.push(format!("  {label:<8} {value}"));
            }
        }
        Err(error) => {
            out.push("engine    stopped".to_string());
            out.push(format!("  {error}"));
            out.push("start it with: anax engine start".to_string());
        }
    }
    out
}

fn image_lines(engine: &EngineConfig) -> Vec<String> {
    let image = match engine::request(&engine.socket, "GET", "/api/image", &Json::Null) {
        Ok(image) => image,
        Err(error) => {
            return vec![
                "no image open".to_string(),
                error,
                "use: anax runtime image create PATH".to_string(),
            ];
        }
    };
    let mut out = Vec::new();
    if let Some(identity) = image.get("identity") {
        out.push(format!(
            "identity  {} v{}",
            identity.get("mindId").and_then(Json::as_str).unwrap_or("-"),
            identity
                .get("version")
                .and_then(Json::as_f64)
                .unwrap_or(0.0)
        ));
    }
    if let Some(signature) = image.get("signature") {
        out.push(format!(
            "signature {}",
            signature.get("state").and_then(Json::as_str).unwrap_or("-")
        ));
    }
    out.push(format!(
        "path      {}",
        image.get("path").and_then(Json::as_str).unwrap_or("-")
    ));
    out.push(String::new());
    if let Some(Json::Obj(compartments)) = image.get("compartments") {
        out.push("compartments".to_string());
        for (name, facets) in compartments {
            out.push(format!(
                "  {name:<24} {} facets",
                facets.as_array().map(<[Json]>::len).unwrap_or(0)
            ));
        }
    }
    if let Some(ledger) = image.get("ledger").and_then(Json::as_array) {
        out.push(format!("ledger    {} records", ledger.len()));
    }
    if let Ok(resource) = engine::request(&engine.socket, "GET", "/api/resource", &Json::Null) {
        out.push(format!(
            "vram      {} MiB used, {} MiB available, device free {}",
            resource
                .get("usedMib")
                .and_then(Json::as_f64)
                .unwrap_or(0.0),
            resource
                .get("availableMib")
                .and_then(Json::as_f64)
                .unwrap_or(0.0),
            resource
                .get("deviceFreeMib")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into())
        ));
    }
    out
}

fn log_lines(n: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(config::log_path()) else {
        return vec!["no engine log yet".to_string()];
    };
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Subscribe to the engine's event stream on a background thread.
fn spawn_event_reader(socket: PathBuf) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixStream;
        let Ok(mut stream) = UnixStream::connect(&socket) else {
            let _ = tx.send("event stream: engine unreachable".to_string());
            return;
        };
        if stream
            .write_all(b"{\"method\":\"GET\",\"path\":\"/api/events\"}\n")
            .is_err()
        {
            return;
        }
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            match line {
                Ok(line) if !line.trim().is_empty() => {
                    if tx.send(line).is_err() {
                        return;
                    }
                }
                _ => return,
            }
        }
    });
    rx
}

/// Run the dashboard until the user quits.
pub fn run(engine: EngineConfig) -> Result<()> {
    use crossterm::{cursor, execute, terminal};

    let mut dashboard = Dashboard::default();
    refresh(&mut dashboard, &engine);
    let events = spawn_event_reader(engine.socket.clone());

    terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;
    let result = event_loop(&mut dashboard, &engine, &events);
    execute!(stdout, terminal::LeaveAlternateScreen, cursor::Show)?;
    terminal::disable_raw_mode()?;
    result
}

fn event_loop(
    dashboard: &mut Dashboard,
    engine: &EngineConfig,
    events: &mpsc::Receiver<String>,
) -> Result<()> {
    use crossterm::event::{self, Event, KeyEventKind};
    loop {
        draw(dashboard)?;
        while let Ok(line) = events.try_recv() {
            dashboard.push_event(clip(&line, 400));
        }
        if event::poll(std::time::Duration::from_millis(250))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    let keep_going = dashboard.handle_key(key.code);
                    if dashboard.refresh {
                        refresh(dashboard, engine);
                    }
                    if !keep_going {
                        return Ok(());
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    }
}

fn draw(dashboard: &Dashboard) -> Result<()> {
    use crossterm::{
        cursor::MoveTo,
        execute,
        style::Print,
        terminal::{self, Clear, ClearType},
    };
    let (width, height) = terminal::size().unwrap_or((80, 24));
    // A PTY can report zero before its window size is set; keep a usable floor.
    let (width, height) = ((width as usize).max(20), (height as usize).max(5));
    let lines = dashboard.screen(width, height);
    let mut stdout = std::io::stdout();
    execute!(stdout, MoveTo(0, 0), Clear(ClearType::All))?;
    for (row, line) in lines.iter().enumerate() {
        execute!(stdout, MoveTo(0, row as u16), Print(line))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyCode;

    #[test]
    fn screen_is_exactly_sized_and_shows_the_active_tab() {
        let dashboard = Dashboard {
            status: vec!["engine    running".into(), "budget    2048 MiB".into()],
            ..Default::default()
        };
        let lines = dashboard.screen(80, 20);
        assert_eq!(lines.len(), 20);
        assert!(lines.iter().all(|l| l.chars().count() <= 80));
        assert!(lines[1].contains("[Status]"));
        assert!(lines.iter().any(|l| l.contains("engine    running")));
        assert_eq!(lines.last().unwrap(), HELP);
    }

    #[test]
    fn keys_switch_tabs_scroll_refresh_and_quit() {
        let mut dashboard = Dashboard::default();
        assert!(dashboard.handle_key(KeyCode::Tab));
        assert_eq!(dashboard.tab, 1);
        assert!(dashboard.handle_key(KeyCode::Char('4')));
        assert_eq!(dashboard.tab, 3);
        assert!(dashboard.handle_key(KeyCode::Char('j')));
        assert_eq!(dashboard.scroll, 1);
        assert!(dashboard.handle_key(KeyCode::Char('k')));
        assert_eq!(dashboard.scroll, 0);
        assert!(dashboard.handle_key(KeyCode::Char('r')));
        assert!(dashboard.refresh);
        assert!(!dashboard.handle_key(KeyCode::Char('q')));
    }

    #[test]
    fn scroll_shows_later_lines_and_never_overflows() {
        let dashboard = Dashboard {
            status: (0..100).map(|i| format!("line {i}")).collect(),
            scroll: 50,
            ..Default::default()
        };
        let lines = dashboard.screen(40, 12);
        assert_eq!(lines.len(), 12);
        assert!(lines.iter().any(|l| l.contains("line 50")));
        assert!(!lines.iter().any(|l| l.contains("line 0")));
    }

    #[test]
    fn long_lines_are_clipped_to_the_width() {
        let dashboard = Dashboard {
            status: vec!["x".repeat(500)],
            ..Default::default()
        };
        for line in dashboard.screen(33, 10) {
            assert!(line.chars().count() <= 33);
        }
    }

    #[test]
    fn events_ring_is_bounded() {
        let mut dashboard = Dashboard::default();
        for i in 0..520 {
            dashboard.push_event(format!("event {i}"));
        }
        assert_eq!(dashboard.events.len(), 500);
        assert_eq!(dashboard.events.last().unwrap(), "event 519");
    }
}
