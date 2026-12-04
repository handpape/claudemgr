mod actions;
mod app;
mod fsops;
mod jobs;
mod marketplace;
mod model;
mod scan;
mod ui;

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{Action, App};

fn main() -> Result<()> {
    let cwd = match env::args().nth(1) {
        Some(arg) => PathBuf::from(arg),
        None => env::current_dir()?,
    };
    let cwd = cwd
        .canonicalize()
        .with_context(|| format!("폴더를 찾을 수 없어요: {}", cwd.display()))?;
    // `claude plugin install --scope project` 같은 명령이 이 폴더를 기준으로 돌도록
    env::set_current_dir(&cwd)?;

    let mut app = App::new(cwd);
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;
        if !event::poll(Duration::from_millis(200))? {
            app.tick();
            continue;
        }
        let Event::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.on_key(key) {
            Action::None => {}
            Action::Quit => return Ok(()),
            Action::Edit(path) => {
                ratatui::restore();
                let result = open_in_editor(&path);
                *terminal = ratatui::init();
                app.reload();
                app.status = Some(match result {
                    Ok(()) => format!("편집 끝: {}", path.display()),
                    Err(e) => format!("편집기를 열지 못했어요: {e}"),
                });
            }
        }
    }
}

/// $VISUAL → $EDITOR → vi. `code -w` 처럼 인자가 붙은 값도 되도록 셸로 실행한다.
fn open_in_editor(path: &Path) -> Result<()> {
    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".into());
    let status = Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(path)
        .status()?;
    anyhow::ensure!(status.success(), "{editor} 가 {status} 로 끝남");
    Ok(())
}
