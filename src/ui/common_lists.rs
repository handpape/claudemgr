//! 목록 화면들이 함께 쓰는 작은 도우미.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, List, ListItem};

use super::theme::*;
use super::{fg, pad, panel};

pub(super) fn selectable_list(
    items: Vec<ListItem<'static>>,
    title: String,
    color: ratatui::style::Color,
) -> List<'static> {
    List::new(items)
        .block(panel(title, color))
        .highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ")
}

pub(super) fn kv(key: &str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(pad(key, 8), fg(MUTED)),
        Span::styled(value.into(), fg(TEXT)),
    ])
}

pub(super) fn dot_or(n: usize) -> Cell<'static> {
    if n == 0 {
        Cell::from(Span::styled("·", fg(DIM)))
    } else {
        Cell::from(n.to_string())
    }
}
