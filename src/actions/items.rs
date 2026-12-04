//! 4 · Skills · Commands · Agents 탭의 관리 기능.

use ratatui::crossterm::event::KeyEvent;

use crate::app::{Action, App};

pub fn on_key(_app: &mut App, _key: KeyEvent) -> Option<Action> {
    None
}

pub fn hints(_app: &App) -> Vec<(&'static str, &'static str)> {
    Vec::new()
}
