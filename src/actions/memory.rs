//! 2 · CLAUDE.md 탭의 관리 기능: 앱 안 편집기와 저장 전 diff.
//!
//! `i` / `⏎` 로 고른 자리의 CLAUDE.md 를 연다(없는 파일이면 새로 만든다).
//! `ctrl+s` 는 바로 쓰지 않고 diff 확인 창을 띄운다. 저장되면 편집기가 닫힌다.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use ratatui_textarea::TextArea;

use crate::app::{Action, App};
use crate::model::Source;
use crate::ui::theme::*;

pub struct Editor {
    pub path: PathBuf,
    pub original: String,
    pub textarea: TextArea<'static>,
    /// 저장 안 하고 닫으려 할 때 한 번 경고했는지
    warned: bool,
}

impl Editor {
    pub fn new(path: PathBuf, original: String) -> Self {
        let lines: Vec<String> = original.lines().map(String::from).collect();
        let mut textarea = TextArea::new(lines);
        textarea.set_line_number_style(Style::new().fg(DIM));
        textarea.set_cursor_line_style(Style::new().bg(SEL_BG));
        textarea.set_cursor_style(Style::new().add_modifier(Modifier::REVERSED));
        Self {
            path,
            original,
            textarea,
            warned: false,
        }
    }

    /// 편집기 내용. 원본이 줄바꿈으로 끝났으면 그대로 유지한다.
    pub fn text(&self) -> String {
        let mut text = self.textarea.lines().join("\n");
        if self.original.is_empty() || self.original.ends_with('\n') {
            text.push('\n');
        }
        text
    }

    pub fn is_dirty(&self) -> bool {
        normalize(&self.text()) != normalize(&self.original)
    }
}

/// 빈 파일과 줄바꿈 하나만 있는 파일을 같게 본다.
fn normalize(s: &str) -> &str {
    s.trim_end_matches('\n')
}

pub fn on_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    if app.memory_editor.is_some() {
        editing_key(app, key);
        return Some(Action::None);
    }
    match key.code {
        KeyCode::Char('i') | KeyCode::Enter => {
            open_editor(app);
            Some(Action::None)
        }
        _ => None,
    }
}

fn open_editor(app: &mut App) {
    let Some(m) = app.snap.memory.get(app.selected()) else {
        return;
    };
    if m.source == Source::Managed {
        app.status = Some("관리 정책 파일은 관리자만 고칠 수 있어요".into());
        return;
    }
    app.memory_editor = Some(Editor::new(m.path.clone(), m.content.clone()));
    app.status = Some(if m.exists {
        "편집 중".into()
    } else {
        "새 파일 — 저장하면 만들어져요".into()
    });
}

fn editing_key(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let Some(editor) = app.memory_editor.as_mut() else {
        return;
    };
    match key.code {
        KeyCode::Char('s') if ctrl => {
            if !editor.is_dirty() {
                app.status = Some("바뀐 것이 없어요".into());
                return;
            }
            let (path, original, text) =
                (editor.path.clone(), editor.original.clone(), editor.text());
            app.confirm_write(path, &original, text);
        }
        KeyCode::Char('q') if ctrl => {
            app.memory_editor = None;
            app.status = Some("편집을 버렸어요".into());
        }
        KeyCode::Esc => {
            if editor.is_dirty() && !editor.warned {
                editor.warned = true;
                app.status =
                    Some("저장 안 됨 — ctrl+s 저장 · 한 번 더 esc 또는 ctrl+q 버리기".into());
            } else {
                app.memory_editor = None;
                app.status = None;
            }
        }
        _ => {
            editor.warned = false;
            editor.textarea.input(key);
        }
    }
}

pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.memory_editor.is_some() {
        vec![
            ("ctrl+s", "저장(diff 확인)"),
            ("esc", "닫기"),
            ("ctrl+q", "버리기"),
        ]
    } else {
        vec![("i", "편집")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_trailing_newline_and_detects_changes() {
        let mut ed = Editor::new("/tmp/x.md".into(), "a\nb\n".into());
        assert_eq!(ed.text(), "a\nb\n");
        assert!(!ed.is_dirty());
        ed.textarea.insert_str("z");
        assert!(ed.is_dirty());
    }

    #[test]
    fn new_empty_file_is_not_dirty() {
        let ed = Editor::new("/tmp/new.md".into(), String::new());
        assert!(!ed.is_dirty());
    }
}
