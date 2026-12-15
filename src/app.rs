//! 화면 상태와 키 처리.
//!
//! 키는 이 순서로 처리한다: 확인 창 → 지금 탭의 핸들러(src/actions/) → 공통 키.
//! 파일을 바꾸는 일은 바로 하지 않고 `confirm` 으로 확인 창을 띄운 뒤 `Pending` 으로 실행한다.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;

use crate::actions;
use crate::fsops::{self, Change};
use crate::jobs::{JobState, Jobs};
use crate::model::{Snapshot, Source};
use crate::scan;

pub const TABS: [&str; 6] = [
    "개요",
    "CLAUDE.md",
    "Plugins",
    "Skills·Cmds",
    "MCP",
    "Settings",
];

pub const TAB_OVERVIEW: usize = 0;
pub const TAB_MEMORY: usize = 1;
pub const TAB_PLUGINS: usize = 2;
pub const TAB_ITEMS: usize = 3;
pub const TAB_MCP: usize = 4;
pub const TAB_SETTINGS: usize = 5;

pub enum Action {
    None,
    Quit,
    /// TUI 를 잠시 내리고 $EDITOR 로 이 파일을 연다 (바로 저장됨)
    Edit(PathBuf),
    /// 사본을 $EDITOR 로 연 뒤, 바뀐 게 있으면 diff 확인 창을 거쳐 저장한다
    EditCopy(PathBuf),
}

/// 확인 창에서 y 를 누르면 실행할 일.
#[derive(Clone, Debug)]
pub enum Pending {
    Write {
        path: PathBuf,
        content: String,
    },
    Trash {
        path: PathBuf,
    },
    Move {
        from: PathBuf,
        to: PathBuf,
    },
    /// 파일이나 폴더를 복사. `replace` 는 복사한 뒤 내용을 바꿀 파일 (대상 안의 경로).
    Copy {
        from: PathBuf,
        to: PathBuf,
        replace: Option<(PathBuf, String)>,
    },
    /// 외부 명령을 백그라운드로 실행 (예: `claude plugin install …`)
    Run {
        label: String,
        argv: Vec<String>,
    },
    /// 외부 명령 여러 개를 한 작업으로 차례로 실행 (예: 마켓 업데이트 → 플러그인 업데이트)
    RunSteps {
        label: String,
        steps: Vec<Vec<String>>,
    },
    /// 마지막 변경 되돌리기
    Undo,
}

pub struct Modal {
    pub title: String,
    pub body: Vec<Line<'static>>,
    pub yes_label: String,
    pub pending: Pending,
    pub scroll: u16,
}

pub struct App {
    pub cwd: PathBuf,
    pub snap: Snapshot,
    pub tab: usize,
    pub sel: [usize; TABS.len()],
    /// 탭마다 오른쪽 미리보기 스크롤
    pub scroll: [u16; TABS.len()],
    pub status: Option<String>,
    pub modal: Option<Modal>,
    pub history: Vec<Change>,
    pub jobs: Jobs,
    /// 2 · CLAUDE.md 탭의 앱 안 편집기
    pub memory_editor: Option<actions::memory::Editor>,
    /// Plugins 탭의 설치됨 / 찾아보기 상태
    pub plugins: actions::plugins::State,
    /// 확인 창에서 y 로 실행이 성공하면 이어서 할 일 (예: 새로 만든 파일을 $EDITOR 로 열기)
    pub after_yes: Option<Action>,
    /// Skills·Cmds 탭의 폼 · 필터 상태
    pub items_ui: actions::items::ItemsUi,
}

impl App {
    pub fn new(cwd: PathBuf) -> Self {
        let snap = scan::scan(&cwd);
        let mut app = Self {
            cwd,
            snap,
            tab: TAB_OVERVIEW,
            sel: [0; TABS.len()],
            scroll: [0; TABS.len()],
            status: None,
            modal: None,
            history: Vec::new(),
            jobs: Jobs::default(),
            memory_editor: None,
            plugins: Default::default(),
            after_yes: None,
            items_ui: Default::default(),
        };
        actions::plugins::refresh(&mut app);
        app
    }

    pub fn reload(&mut self) {
        self.snap = scan::scan(&self.cwd);
        actions::plugins::refresh(self);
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

    /// 확인 창을 띄운다. y 를 누르면 `pending` 을 실행한다.
    pub fn confirm(
        &mut self,
        title: impl Into<String>,
        body: Vec<Line<'static>>,
        yes_label: &str,
        pending: Pending,
    ) {
        self.modal = Some(Modal {
            title: title.into(),
            body,
            yes_label: yes_label.into(),
            pending,
            scroll: 0,
        });
        self.after_yes = None;
    }

    /// 저장 전 확인 창: unified diff 와 백업 위치를 보여 준다.
    pub fn confirm_write(&mut self, path: PathBuf, original: &str, new: String) {
        let (mut body, added, removed) = crate::ui::diff::diff_lines(original, &new);
        body.push(Line::default());
        body.push(Line::raw(if path.exists() {
            format!("백업 → {}/backups/", crate::fsops::data_dir().display())
        } else {
            "새 파일을 만들어요".to_string()
        }));
        let title = format!("저장할까요? {}  +{added} −{removed}", path.display());
        self.confirm(title, body, "저장", Pending::Write { path, content: new });
    }

    /// 이벤트가 없을 때 주기적으로 불린다: 끝난 백그라운드 작업을 반영.
    pub fn tick(&mut self) {
        let finished = self.jobs.poll();
        if finished.is_empty() {
            return;
        }
        for job in &finished {
            self.status = Some(match &job.state {
                JobState::Done => format!("✓ {}", job.label),
                JobState::Failed(why) => format!("✗ {} ({why})", job.label),
                JobState::Running => continue,
            });
        }
        self.reload();
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        if self.modal.is_some() {
            return self.on_modal_key(key);
        }
        if let Some(action) = actions::on_key(self, key) {
            return action;
        }
        self.status = None;
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
            KeyCode::Char(c @ '1'..='6') => self.tab = (c as u8 - b'1') as usize,
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                self.tab = (self.tab + 1) % TABS.len()
            }
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len()
            }
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Home | KeyCode::Char('g') => self.select(0),
            KeyCode::End | KeyCode::Char('G') => self.select(self.len(self.tab).saturating_sub(1)),
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.scroll_by(10)
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.scroll_by(-10)
            }
            KeyCode::Char('J') => self.scroll_by(3),
            KeyCode::Char('K') => self.scroll_by(-3),
            KeyCode::Char('r') => {
                self.reload();
                self.status = Some("다시 읽었어요".into());
            }
            KeyCode::Char('u') => self.ask_undo(),
            KeyCode::Char('e') => return self.edit_target(),
            _ => {}
        }
        Action::None
    }

    fn on_modal_key(&mut self, key: KeyEvent) -> Action {
        let Some(modal) = self.modal.as_mut() else {
            return Action::None;
        };
        match key.code {
            KeyCode::Char('y') | KeyCode::Enter => {
                if let Some(m) = self.modal.take() {
                    let then = self.after_yes.take();
                    if self.apply(m.pending) {
                        return then.unwrap_or(Action::None);
                    }
                }
            }
            KeyCode::Char('n') | KeyCode::Esc => {
                self.modal = None;
                self.after_yes = None;
                self.status = Some("취소했어요".into());
            }
            KeyCode::Char('j') | KeyCode::Down => modal.scroll = modal.scroll.saturating_add(1),
            KeyCode::Char('k') | KeyCode::Up => modal.scroll = modal.scroll.saturating_sub(1),
            _ => {}
        }
        Action::None
    }

    /// 실행하고 성공했는지 돌려준다.
    fn apply(&mut self, pending: Pending) -> bool {
        let result: anyhow::Result<String> = match pending {
            Pending::Write { path, content } => fsops::write_file(&path, &content).map(|c| {
                if self.memory_editor.as_ref().is_some_and(|e| e.path == path) {
                    self.memory_editor = None;
                }
                self.record(c)
            }),
            Pending::Trash { path } => fsops::trash(&path).map(|c| self.record(c)),
            Pending::Move { from, to } => fsops::move_to(&from, &to).map(|c| self.record(c)),
            Pending::Copy { from, to, replace } => {
                let replace = replace.as_ref().map(|(p, c)| (p.as_path(), c.as_str()));
                fsops::copy_to(&from, &to, replace).map(|c| self.record(c))
            }
            Pending::Run { label, argv } => {
                self.jobs.spawn(label.clone(), argv);
                Ok(format!("실행 중: {label}"))
            }
            Pending::RunSteps { label, steps } => {
                self.jobs.spawn_steps(label.clone(), steps);
                Ok(format!("실행 중: {label}"))
            }
            Pending::Undo => match self.history.pop() {
                Some(change) => fsops::undo(&change),
                None => Ok("되돌릴 변경이 없어요".into()),
            },
        };
        let ok = result.is_ok();
        self.status = Some(result.unwrap_or_else(|e| format!("실패: {e:#}")));
        self.reload();
        ok
    }

    fn record(&mut self, change: Change) -> String {
        let text = change.describe();
        self.history.push(change);
        text
    }

    fn ask_undo(&mut self) {
        match self.history.last() {
            Some(change) => {
                let body = vec![Line::raw(change.describe())];
                self.confirm("마지막 변경 되돌리기", body, "되돌리기", Pending::Undo);
            }
            None => self.status = Some("이번 실행에서 바꾼 것이 없어요".into()),
        }
    }

    pub fn select(&mut self, index: usize) {
        self.sel[self.tab] = index;
        self.scroll[self.tab] = 0;
    }

    fn step(&mut self, delta: isize) {
        let n = self.len(self.tab);
        if n == 0 {
            return;
        }
        let next = (self.sel[self.tab] as isize + delta).clamp(0, n as isize - 1) as usize;
        self.select(next);
    }

    fn scroll_by(&mut self, delta: i32) {
        let s = &mut self.scroll[self.tab];
        *s = (*s as i32 + delta).max(0) as u16;
    }

    /// 지금 고른 항목의 파일. 플러그인 · 관리 정책 파일은 열지 않는다.
    fn edit_target(&mut self) -> Action {
        let i = self.selected();
        let s = &self.snap;
        let found: Option<(PathBuf, Source)> = match self.tab {
            TAB_MEMORY => s.memory.get(i).map(|m| (m.path.clone(), m.source.clone())),
            TAB_ITEMS => s
                .items
                .get(i)
                .map(|it| (it.path.clone(), it.source.clone())),
            TAB_SETTINGS => s
                .settings
                .get(i)
                .and_then(|st| s.settings_files.iter().find(|f| f.source == st.source))
                .map(|f| (f.path.clone(), f.source.clone())),
            _ => None,
        };
        match found {
            Some((_, Source::Plugin(_))) => {
                self.status = Some("플러그인 파일은 직접 고치지 않아요".into());
                Action::None
            }
            Some((_, Source::Managed)) => {
                self.status = Some("관리 정책 파일은 관리자만 고칠 수 있어요".into());
                Action::None
            }
            Some((path, _)) => Action::EditCopy(path),
            None => {
                self.status = Some("이 화면에서는 열 파일이 없어요".into());
                Action::None
            }
        }
    }
}
