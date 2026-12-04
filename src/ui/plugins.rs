//! 3 · Plugins: 설치된 플러그인 표와 구성 요소.


use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState, Wrap};

use super::theme::*;
use super::{fg, panel, tilde};
use crate::app::App;
use crate::model::Source;
use super::common_lists::{dot_or, kv};

// ── 3 · Plugins ───────────────────────────────────────────

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let table_h = s.plugins.len() as u16 + 3;
    let [top, bottom] = Layout::vertical([Constraint::Length(table_h), Constraint::Min(0)]).areas(area);

    let header = Row::new(["", "이름", "마켓플레이스", "버전", "skill", "cmd", "agent", "hook", "MCP"])
        .style(fg(MUTED));
    let rows: Vec<Row> = s
        .plugins
        .iter()
        .map(|p| {
            Row::new(vec![
                Cell::from(Span::styled(if p.enabled { "●" } else { "○" }, fg(if p.enabled { GREEN } else { DIM }))),
                Cell::from(p.name.clone()),
                Cell::from(Span::styled(p.marketplace.clone(), fg(MUTED))),
                Cell::from(p.version.clone()),
                dot_or(p.skills),
                dot_or(p.commands),
                dot_or(p.agents),
                Cell::from(if p.has_hooks { Span::styled("✓", fg(YELLOW)) } else { Span::styled("·", fg(DIM)) }),
                Cell::from(if p.mcp.is_empty() { Span::styled("·", fg(DIM)) } else { Span::raw(p.mcp.join(",")) }),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(2),
        Constraint::Length(22),
        Constraint::Length(26),
        Constraint::Length(9),
        Constraint::Length(6),
        Constraint::Length(5),
        Constraint::Length(6),
        Constraint::Length(5),
        Constraint::Min(6),
    ];
    let enabled = s.plugins.iter().filter(|p| p.enabled).count();
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel(format!("설치된 플러그인 {} · 켜짐 {enabled}", s.plugins.len()), BLUE))
        .row_highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ");
    let mut state = TableState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(table, top, &mut state);

    let Some(p) = s.plugins.get(app.selected()) else { return };
    let [comp, detail] = Layout::horizontal([Constraint::Length(44), Constraint::Min(0)])
        .spacing(1)
        .areas(bottom);

    let source = Source::Plugin(p.name.clone());
    let lines: Vec<Line> = s
        .items
        .iter()
        .filter(|i| i.source == source)
        .map(|i| {
            Line::from(vec![
                Span::styled(format!("{:<6}", i.kind.tag()), fg(PURPLE)),
                Span::styled(i.name.clone(), fg(TEXT)),
            ])
        })
        .collect();
    let comp_body = if lines.is_empty() {
        let why = if p.enabled { "스킬 · 명령 · 에이전트 없음" } else { "꺼진 플러그인은 구성 요소를 읽지 않아요" };
        vec![Line::styled(why, fg(DIM))]
    } else {
        lines
    };
    frame.render_widget(
        Paragraph::new(comp_body).block(panel(format!("{} › 구성 요소", p.name), PURPLE)),
        comp,
    );

    let mut info = vec![
        kv("ID", p.id.clone()),
        kv("상태", if p.enabled { "켜짐" } else { "꺼짐" }),
        kv("버전", p.version.clone()),
        kv("경로", tilde(&p.path, &s.home)),
        kv("MCP", if p.mcp.is_empty() { "없음".into() } else { p.mcp.join(", ") }),
        kv("훅", if p.has_hooks { "있음 (hooks/hooks.json)" } else { "없음" }),
        Line::default(),
    ];
    info.push(Line::styled(
        p.description.clone().unwrap_or_else(|| "(plugin.json 에 설명 없음)".into()),
        fg(MUTED),
    ));
    frame.render_widget(
        Paragraph::new(info).wrap(Wrap { trim: false }).block(panel(p.name.clone(), TEXT)),
        detail,
    );
}
