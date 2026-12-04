//! 2 · CLAUDE.md: 왼쪽 로드 체인, 오른쪽 고른 파일 본문.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

use super::theme::*;
use super::{badge, fg, lr, md_lines, panel, short_path};
use crate::app::App;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let [left, right] = Layout::horizontal([Constraint::Length(52), Constraint::Min(0)])
        .spacing(1)
        .areas(area);

    let w = left.width.saturating_sub(4);
    let items: Vec<ListItem> = s
        .memory
        .iter()
        .map(|m| {
            let color = if m.exists { TEXT } else { DIM };
            let status = if m.exists {
                Span::styled(format!("● {}줄", m.line_count()), fg(GREEN))
            } else {
                Span::styled("없음", fg(DIM))
            };
            ListItem::new(vec![
                lr(
                    vec![
                        badge(&m.source),
                        Span::styled(format!(" {}", m.source.label()), fg(color)),
                    ],
                    vec![status],
                    w,
                ),
                Line::styled(
                    format!("  {}", short_path(&m.path, &s.cwd, &s.home)),
                    fg(if m.exists { MUTED } else { DIM }),
                ),
            ])
        })
        .collect();

    let existing: Vec<_> = s.memory.iter().filter(|m| m.exists).collect();
    let total_lines: usize = existing.iter().map(|m| m.line_count()).sum();
    let total_tokens: usize = existing.iter().map(|m| m.approx_tokens()).sum();
    let title = format!(
        "로드 체인 · {} 파일 · {total_lines}줄 · ~{total_tokens} 토큰",
        existing.len()
    );

    let list = List::new(items)
        .block(panel(title, ACCENT))
        .highlight_style(ratatui::style::Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ");
    let mut state = ListState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(list, left, &mut state);

    if let Some(editor) = &app.memory_editor {
        let dirty = if editor.is_dirty() {
            " ● 저장 안 됨"
        } else {
            ""
        };
        let title = format!(
            "편집 중 · {}{dirty}",
            short_path(&editor.path, &s.cwd, &s.home)
        );
        let block = panel(title, YELLOW).border_style(fg(YELLOW));
        let inner = block.inner(right);
        frame.render_widget(block, right);
        frame.render_widget(&editor.textarea, inner);
        return;
    }

    let Some(m) = s.memory.get(app.selected()) else {
        return;
    };
    let title = short_path(&m.path, &s.cwd, &s.home);
    let body = if m.exists {
        md_lines(&m.content, true)
    } else {
        vec![
            Line::styled("이 파일은 아직 없어요.", fg(MUTED)),
            Line::default(),
            Line::from(vec![
                Span::styled(" i ", ratatui::style::Style::new().bg(BORDER).fg(TEXT)),
                Span::styled(
                    " 를 누르면 새로 만들 수 있어요 (e 는 외부 편집기).",
                    fg(MUTED),
                ),
            ]),
        ]
    };
    frame.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: false })
            .scroll((app.scroll[app.tab], 0))
            .block(panel(title, TEXT)),
        right,
    );
}
