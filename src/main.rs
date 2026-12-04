mod actions;
mod app;
mod exceptions;
mod fsops;
mod jobs;
mod marketplace;
mod merge;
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

const HELP: &str = "\
claudemgr — Claude Code 설정(CLAUDE.md, settings, 플러그인, 스킬, MCP, 훅)을 보고 관리하는 터미널 앱

사용법:
  claudemgr [폴더]     폴더 기준으로 실행 (없으면 현재 폴더)
  claudemgr --version  버전 출력
  claudemgr --help     이 도움말

키: 1-6 탭 · j/k 이동 · J/K 스크롤 · e 편집기 · u 되돌리기 · r 다시 읽기 · q 종료";

fn main() -> Result<()> {
    let cwd = match env::args().nth(1).as_deref() {
        Some("-V" | "--version") => {
            println!("claudemgr {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("-h" | "--help") => {
            println!("{HELP}");
            return Ok(());
        }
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
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.on_key(key) {
            Action::None => {}
            Action::Quit => return Ok(()),
            Action::EditCopy(path) => {
                ratatui::restore();
                let result = edit_copy(&path);
                *terminal = ratatui::init();
                match result {
                    Ok(Some((original, new))) => app.confirm_write(path, &original, new),
                    Ok(None) => app.status = Some("바뀐 것이 없어요".into()),
                    Err(e) => app.status = Some(format!("편집기를 열지 못했어요: {e:#}")),
                }
            }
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

/// 사본을 편집기로 연다. 바뀌었으면 (원본, 새 내용).
fn edit_copy(path: &Path) -> Result<Option<(String, String)>> {
    let original = std::fs::read_to_string(path).unwrap_or_default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let dir = fsops::data_dir().join("tmp");
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(name);
    std::fs::write(&tmp, &original)?;
    let edited = open_in_editor(&tmp).and_then(|()| Ok(std::fs::read_to_string(&tmp)?));
    let _ = std::fs::remove_file(&tmp);
    let new = edited?;
    Ok((new != original).then_some((original, new)))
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
