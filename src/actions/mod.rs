//! 탭마다의 관리 기능. 각 탭은 자기 파일 하나만 가진다:
//! - `on_key` : 이 탭에서 먼저 처리할 키. 처리했으면 `Some(Action)`, 아니면 `None` (공통 키로 넘어감).
//!   입력 칸처럼 모든 키를 받아야 할 때도 여기서 `Some` 을 돌려 가로챈다.
//! - `hints`  : 아래 키 안내 줄에 덧붙일 (키, 설명).
//!
//! 파일을 바꿀 때는 `app.confirm(…, Pending::…)` 으로 확인 창을 띄운다. 직접 쓰지 않는다.

pub mod items;
pub mod memory;
pub mod plugins;

use ratatui::crossterm::event::KeyEvent;

use crate::app::{self, Action, App};

pub fn on_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    match app.tab {
        app::TAB_MEMORY => memory::on_key(app, key),
        app::TAB_PLUGINS => plugins::on_key(app, key),
        app::TAB_ITEMS => items::on_key(app, key),
        _ => None,
    }
}

pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    match app.tab {
        app::TAB_MEMORY => memory::hints(app),
        app::TAB_PLUGINS => plugins::hints(app),
        app::TAB_ITEMS => items::hints(app),
        _ => Vec::new(),
    }
}
