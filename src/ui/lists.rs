//! 3–6 탭: 목록 + 미리보기 화면들.

use std::fs;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap};
use serde_json::Value;

use super::theme::*;
use super::{badge, bold, fg, lr, md_lines, pad, panel, tilde};
use crate::app::App;
use crate::model::Source;
use crate::scan::mask_values;

fn selectable_list(items: Vec<ListItem<'static>>, title: String, color: ratatui::style::Color) -> List<'static> {
    List::new(items)
        .block(panel(title, color))
        .highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ")
}

fn kv(key: &str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(pad(key, 8), fg(MUTED)),
        Span::styled(value.into(), fg(TEXT)),
    ])
}

fn dot_or(n: usize) -> Cell<'static> {
    if n == 0 {
        Cell::from(Span::styled("·", fg(DIM)))
    } else {
        Cell::from(n.to_string())
    }
}

// ── 3 · Plugins ───────────────────────────────────────────

pub fn plugins(frame: &mut Frame, area: Rect, app: &App) {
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

// ── 4 · Skills · Commands · Agents ────────────────────────

pub fn items(frame: &mut Frame, area: Rect, app: &App) {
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
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel(it.name.clone(), TEXT)),
        right,
    );
}

// ── 5 · MCP ───────────────────────────────────────────────

pub fn mcp(frame: &mut Frame, area: Rect, app: &App) {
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
                vec![Span::styled(m.name.clone(), fg(TEXT)), Span::styled(format!("  {}", m.kind), fg(MUTED))],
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
            Paragraph::new(Line::styled("설정된 MCP 서버가 없어요", fg(DIM))).block(panel("MCP", TEXT)),
            right,
        );
        return;
    };
    let mut lines = vec![
        Line::from(vec![Span::styled(pad("출처", 8), fg(MUTED)), badge(&m.source), Span::raw(format!(" {}", m.source.label()))]),
        kv("종류", m.kind.clone()),
        kv("실행", m.detail.clone()),
        Line::default(),
        Line::styled("───── 설정 (env · headers 값은 가림) ─────", fg(DIM)),
    ];
    let json = serde_json::to_string_pretty(&m.config).unwrap_or_default();
    lines.extend(json.lines().map(|l| Line::styled(l.to_string(), fg(TEXT))));
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel(m.name.clone(), TEXT)),
        right,
    );
}

// ── 6 · Settings · Hooks ──────────────────────────────────

fn summary(v: &Value) -> String {
    match v {
        Value::Object(o) => format!("{{{} 키}}", o.len()),
        Value::Array(a) => format!("[{} 항목]", a.len()),
        other => {
            let s = other.to_string();
            if s.chars().count() > 40 { format!("{}…", s.chars().take(40).collect::<String>()) } else { s }
        }
    }
}

pub fn settings(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let [left, right] = Layout::horizontal([Constraint::Percentage(50), Constraint::Min(0)])
        .spacing(1)
        .areas(area);
    let files_h = s.settings_files.len() as u16 + 2;
    let [list_area, files_area] =
        Layout::vertical([Constraint::Min(5), Constraint::Length(files_h)]).areas(left);

    let w = list_area.width.saturating_sub(4);
    let list: Vec<ListItem> = s
        .settings
        .iter()
        .map(|st| {
            ListItem::new(lr(
                vec![
                    Span::styled(format!("{:<24}", st.key), fg(TEXT)),
                    Span::styled(summary(&st.value), fg(MUTED)),
                ],
                vec![badge(&st.source)],
                w,
            ))
        })
        .collect();
    let list = selectable_list(list, format!("최종 적용 값 · {} 키", s.settings.len()), ACCENT);
    let mut state = ListState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(list, list_area, &mut state);

    let fw = files_area.width.saturating_sub(2);
    let files: Vec<Line> = s
        .settings_files
        .iter()
        .map(|f| {
            let color = if f.exists { TEXT } else { DIM };
            let right = if f.exists {
                Span::styled(format!("● {} 키", f.keys), fg(GREEN))
            } else {
                Span::styled("없음", fg(DIM))
            };
            lr(
                vec![badge(&f.source), Span::styled(format!(" {}", tilde(&f.path, &s.home)), fg(color))],
                vec![right],
                fw,
            )
        })
        .collect();
    frame.render_widget(
        Paragraph::new(files).block(panel("파일 · 우선순위 [M] › [L] › [P] › [G]", MUTED)),
        files_area,
    );

    let [value_area, hooks_area] =
        Layout::vertical([Constraint::Percentage(45), Constraint::Min(0)]).areas(right);

    if let Some(st) = s.settings.get(app.selected()) {
        let mut value = st.value.clone();
        if st.key == "env"
            && let Some(obj) = value.as_object_mut()
        {
            mask_values(obj);
        }
        let mut lines = vec![Line::from(vec![
            Span::styled("출처 ", fg(MUTED)),
            badge(&st.source),
            Span::raw(format!(" {}", st.source.label())),
        ])];
        if !st.overridden.is_empty() {
            let mut spans = vec![Span::styled("덮어씀 ", fg(MUTED))];
            for o in &st.overridden {
                spans.push(badge(o));
                spans.push(Span::raw(" "));
            }
            lines.push(Line::from(spans));
        }
        lines.push(Line::default());
        let json = serde_json::to_string_pretty(&value).unwrap_or_default();
        lines.extend(json.lines().map(|l| Line::styled(l.to_string(), fg(TEXT))));
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel(st.key.clone(), TEXT)),
            value_area,
        );
    }

    let hw = hooks_area.width.saturating_sub(2);
    let mut lines = Vec::new();
    let mut last_event = "";
    for h in &s.hooks {
        if h.event != last_event {
            lines.push(Line::styled(h.event.clone(), bold(YELLOW)));
            last_event = &h.event;
        }
        let matcher = h.matcher.as_deref().map(|m| format!("[{m}] ")).unwrap_or_default();
        lines.push(lr(
            vec![Span::styled(format!("  └ {matcher}{}", tilde(std::path::Path::new(&h.command), &s.home)), fg(TEXT))],
            vec![badge(&h.source)],
            hw,
        ));
    }
    if lines.is_empty() {
        lines.push(Line::styled("등록된 훅이 없어요", fg(DIM)));
    }
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel(format!("Hooks {}", s.hooks.len()), YELLOW)),
        hooks_area,
    );
}
