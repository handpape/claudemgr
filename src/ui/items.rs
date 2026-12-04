//! 4 · Skills · Commands · Agents.

use std::fs;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, ListState, Paragraph, Wrap};

use super::theme::*;
use super::{badge, fg, lr, md_lines, pad, panel, tilde};
use crate::app::App;
use super::common_lists::{kv, selectable_list};

// ── 4 · Skills · Commands · Agents ────────────────────────

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let [left, right] = Layout::horizontal([Constraint::Percentage(45), Constraint::Min(0)])
        .spacing(1)
        .areas(area);

    let w = left.width.saturating_sub(4);
    let list: Vec<ListItem> = s
        .items
        .iter()
        .map(|i| {
            let mut right = Vec::new();
            if i.synced {
                right.push(Span::styled("동기화 ", fg(DIM)));
            }
            right.push(badge(&i.source));
            ListItem::new(lr(
                vec![
                    Span::styled(format!("{:<6}", i.kind.tag()), fg(PURPLE)),
                    Span::styled(i.name.clone(), fg(TEXT)),
                ],
                right,
                w,
            ))
        })
        .collect();
    let list = selectable_list(list, format!("Skills · Commands · Agents {}", s.items.len()), PURPLE);
    let mut state = ListState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(list, left, &mut state);

    let Some(it) = s.items.get(app.selected()) else { return };
    let mut lines = vec![
        Line::from(vec![Span::styled(pad("출처", 8), fg(MUTED)), badge(&it.source), Span::raw(format!(" {}", it.source.label()))]),
        kv("파일", tilde(&it.path, &s.home)),
        kv("설명", it.description.clone().unwrap_or_else(|| "(없음)".into())),
        Line::default(),
        Line::styled("───── 본문 ─────", fg(DIM)),
    ];
    let content = fs::read_to_string(&it.path).unwrap_or_default();
    lines.extend(md_lines(&content, false));
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((app.scroll[app.tab], 0)).block(panel(it.name.clone(), TEXT)),
        right,
    );
}
