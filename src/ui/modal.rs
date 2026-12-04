//! 확인 창: 바꾸기 전에 무엇이 바뀌는지 보여 주고 y / n 을 받는다.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use super::theme::*;
use super::{bold, fg};
use crate::app::Modal;

pub fn draw(frame: &mut Frame, modal: &Modal) {
    let area = centered(frame.area(), 90, modal.body.len() as u16 + 6);
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(YELLOW))
        .style(Style::new().bg(BAR_BG))
        .title(Span::styled(format!(" {} ", modal.title), bold(YELLOW)));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [body, keys] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(
        Paragraph::new(modal.body.clone())
            .wrap(Wrap { trim: false })
            .scroll((modal.scroll, 0)),
        body,
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" y ", Style::new().bg(GREEN).fg(INK)),
            Span::styled(format!(" {}   ", modal.yes_label), fg(TEXT)),
            Span::styled(" n ", Style::new().bg(BORDER).fg(TEXT)),
            Span::styled(" 취소   ", fg(TEXT)),
            Span::styled(" j/k ", Style::new().bg(BORDER).fg(TEXT)),
            Span::styled(" 스크롤", fg(MUTED)),
        ])),
        keys,
    );
}

fn centered(area: Rect, max_width: u16, height: u16) -> Rect {
    let w = max_width.min(area.width.saturating_sub(4));
    let h = height.min(area.height.saturating_sub(2));
    let [row] = Layout::vertical([Constraint::Length(h)])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(w)])
        .flex(Flex::Center)
        .areas(row);
    cell
}
