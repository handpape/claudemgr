//! 화면 상태와 키 처리.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::{Snapshot, Source};
use crate::scan;

pub const TABS: [&str; 6] = ["개요", "CLAUDE.md", "Plugins", "Skills·Cmds", "MCP", "Settings"];

pub const TAB_OVERVIEW: usize = 0;
pub const TAB_MEMORY: usize = 1;
pub const TAB_PLUGINS: usize = 2;
pub const TAB_ITEMS: usize = 3;
pub const TAB_MCP: usize = 4;
pub const TAB_SETTINGS: usize = 5;

pub enum Action {
    None,
    Quit,
    /// TUI 를 잠시 내리고 $EDITOR 로 이 파일을 연다
    Edit(PathBuf),
}

pub struct App {
    pub cwd: PathBuf,
    pub snap: Snapshot,
    pub tab: usize,
    pub sel: [usize; TABS.len()],
    pub status: Option<String>,
}

impl App {
    pub fn new(cwd: PathBuf) -> Self {
        let snap = scan::scan(&cwd);
        Self {
            cwd,
            snap,
            tab: TAB_OVERVIEW,
            sel: [0; TABS.len()],
            status: None,
        }
    }

    pub fn reload(&mut self) {
        self.snap = scan::scan(&self.cwd);
        for tab in 0..TABS.len() {
            let n = self.len(tab);
            self.sel[tab] = self.sel[tab].min(n.saturating_sub(1));
        }
    }

    pub fn len(&self, tab: usize) -> usize {
        match tab {
            TAB_MEMORY => self.snap.memory.len(),
            TAB_PLUGINS => self.snap.plugins.len(),
            TAB_ITEMS => self.snap.items.len(),
            TAB_MCP => self.snap.mcp.len(),
            TAB_SETTINGS => self.snap.settings.len(),
            _ => 0,
        }
    }

    pub fn selected(&self) -> usize {
        self.sel[self.tab]
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        self.status = None;
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return Action::Quit,
            KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
            KeyCode::Char(c @ '1'..='6') => self.tab = (c as u8 - b'1') as usize,
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.tab = (self.tab + 1) % TABS.len(),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len()
            }
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Home | KeyCode::Char('g') => self.sel[self.tab] = 0,
            KeyCode::End | KeyCode::Char('G') => self.sel[self.tab] = self.len(self.tab).saturating_sub(1),
            KeyCode::Char('r') => {
                self.reload();
                self.status = Some("다시 읽었어요".into());
            }
            KeyCode::Char('e') => return self.edit_target(),
            _ => {}
        }
        Action::None
    }

    fn step(&mut self, delta: isize) {
        let n = self.len(self.tab);
        if n == 0 {
            return;
        }
        let s = &mut self.sel[self.tab];
        *s = (*s as isize + delta).clamp(0, n as isize - 1) as usize;
    }

    /// 지금 고른 항목의 파일. 플러그인 · 관리 정책 파일은 열지 않는다.
    fn edit_target(&mut self) -> Action {
        let i = self.selected();
        let s = &self.snap;
        let found: Option<(PathBuf, Source)> = match self.tab {
            TAB_MEMORY => s.memory.get(i).map(|m| (m.path.clone(), m.source.clone())),
            TAB_ITEMS => s.items.get(i).map(|it| (it.path.clone(), it.source.clone())),
            TAB_SETTINGS => s
                .settings
                .get(i)
                .and_then(|st| s.settings_files.iter().find(|f| f.source == st.source))
                .map(|f| (f.path.clone(), f.source.clone())),
            _ => None,
        };
        match found {
            Some((_, Source::Plugin(_))) => {
                self.status = Some("플러그인 파일은 직접 고치지 않아요 (복제 기능은 다음 단계)".into());
                Action::None
            }
            Some((_, Source::Managed)) => {
                self.status = Some("관리 정책 파일은 관리자만 고칠 수 있어요".into());
                Action::None
            }
            Some((path, _)) => Action::Edit(path),
            None => {
                self.status = Some("이 화면에서는 열 파일이 없어요".into());
                Action::None
            }
        }
    }
}
