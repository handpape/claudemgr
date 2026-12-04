//! 5 · MCP 서버.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, ListState, Paragraph, Wrap};

use super::common_lists::{kv, selectable_list};
use super::theme::*;
use super::{badge, fg, lr, pad, panel};
use crate::app::App;

// ── 5 · MCP ───────────────────────────────────────────────

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let [left, right] = Layout::horizontal([Constraint::Length(48), Constraint::Min(0)])
        .spacing(1)
        .areas(area);

    let w = left.width.saturating_sub(4);
    let list: Vec<ListItem> = s
        .mcp
        .iter()
        .map(|m| {
            ListItem::new(lr(
                vec![
                    Span::styled(m.name.clone(), fg(TEXT)),
                    Span::styled(format!("  {}", m.kind), fg(MUTED)),
                ],
                vec![badge(&m.source)],
                w,
            ))
        })
        .collect();
    let list = selectable_list(list, format!("MCP 서버 {}", s.mcp.len()), GREEN);
    let mut state = ListState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(list, left, &mut state);

    let Some(m) = s.mcp.get(app.selected()) else {
        frame.render_widget(
            Paragraph::new(Line::styled("설정된 MCP 서버가 없어요", fg(DIM)))
                .block(panel("MCP", TEXT)),
            right,
        );
        return;
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled(pad("출처", 8), fg(MUTED)),
            badge(&m.source),
            Span::raw(format!(" {}", m.source.label())),
        ]),
        kv("종류", m.kind.clone()),
        kv("실행", m.detail.clone()),
        Line::default(),
        Line::styled("───── 설정 (env · headers 값은 가림) ─────", fg(DIM)),
    ];
    let json = serde_json::to_string_pretty(&m.config).unwrap_or_default();
    lines.extend(json.lines().map(|l| Line::styled(l.to_string(), fg(TEXT))));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((app.scroll[app.tab], 0))
            .block(panel(m.name.clone(), TEXT)),
        right,
    );
}
