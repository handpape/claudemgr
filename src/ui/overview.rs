//! 1 · 개요: 출처 트리, 개수 카드, CLAUDE.md 로드 순서, 확인할 것.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::theme::*;
use super::{badge, bold, fg, lr, md_lines, panel, short_path, tilde};
use crate::app::App;
use crate::model::{ItemKind, Source};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let [left, right] = Layout::horizontal([Constraint::Length(38), Constraint::Min(0)])
        .spacing(1)
        .areas(area);
    draw_sources(frame, left, app);

    let warn_h = app.snap.warnings.len().max(1) as u16 + 2;
    let [cards, chain, warn] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Min(8),
        Constraint::Length(warn_h),
    ])
    .areas(right);
    draw_cards(frame, cards, app);
    draw_chain(frame, chain, app);
    draw_warnings(frame, warn, app);
}

fn draw_sources(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let w = area.width.saturating_sub(2);
    let row = |name: &str, value: String, present: bool| -> Line<'static> {
        let color = if present { TEXT } else { DIM };
        lr(
            vec![Span::styled(format!("   {name}"), fg(color))],
            vec![Span::styled(value, fg(if present { MUTED } else { DIM }))],
            w,
        )
    };
    let count = |src: &Source, kind| s.items_of(src, kind);
    let global_md = s.memory.iter().find(|m| m.source == Source::Global);
    let global_settings = s.settings_files.iter().find(|f| f.source == Source::Global);
    let project_md = s
        .memory
        .iter()
        .filter(|m| m.source == Source::Project)
        .find(|m| m.exists);

    let mut lines = vec![Line::styled("▾ 전역 ~/.claude", fg(MUTED))];
    lines.push(match global_md {
        Some(m) if m.exists => row("CLAUDE.md", format!("{}줄", m.line_count()), true),
        _ => row("CLAUDE.md", "없음".into(), false),
    });
    lines.push(match global_settings {
        Some(f) if f.exists => row("settings.json", format!("{} 키", f.keys), true),
        _ => row("settings.json", "없음".into(), false),
    });
    for (name, kind) in [
        ("commands/", ItemKind::Command),
        ("skills/", ItemKind::Skill),
        ("agents/", ItemKind::Agent),
    ] {
        let n = count(&Source::Global, kind);
        lines.push(row(name, n.to_string(), n > 0));
    }
    lines.push(row(
        "plugins/",
        s.plugins.len().to_string(),
        !s.plugins.is_empty(),
    ));

    lines.push(Line::default());
    lines.push(Line::styled("▾ 프로젝트 ./", fg(MUTED)));
    lines.push(match project_md {
        Some(m) => row("CLAUDE.md", format!("{}줄", m.line_count()), true),
        None => row("CLAUDE.md", "없음".into(), false),
    });
    let dot_claude = s.cwd.join(".claude").is_dir();
    lines.push(row(
        ".claude/",
        if dot_claude { "있음" } else { "없음" }.into(),
        dot_claude,
    ));
    let mcp_json = s.cwd.join(".mcp.json").is_file();
    lines.push(row(
        ".mcp.json",
        if mcp_json { "있음" } else { "없음" }.into(),
        mcp_json,
    ));

    lines.push(Line::default());
    lines.push(Line::styled("▾ 사용자 ~/.claude.json", fg(MUTED)));
    let user_mcp = s.mcp.iter().filter(|m| m.source == Source::Global).count();
    lines.push(row("mcpServers", user_mcp.to_string(), user_mcp > 0));

    frame.render_widget(Paragraph::new(lines).block(panel("출처", ACCENT)), area);
}

fn draw_cards(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let enabled = s.plugins.iter().filter(|p| p.enabled).count();
    let markets: std::collections::BTreeSet<&str> =
        s.plugins.iter().map(|p| p.marketplace.as_str()).collect();
    let mine = s.items.iter().filter(|i| !i.source.is_plugin()).count();
    let mcp_plugin = s.mcp.iter().filter(|m| m.source.is_plugin()).count();
    let events: std::collections::BTreeSet<&str> =
        s.hooks.iter().map(|h| h.event.as_str()).collect();

    let cards: [(&str, Color, usize, String); 4] = [
        (
            "Plugins",
            BLUE,
            s.plugins.len(),
            format!("켜짐 {enabled} · 마켓 {}", markets.len()),
        ),
        (
            "Skills·Cmds",
            PURPLE,
            s.items.len(),
            format!("내 것 {mine} · ⊕ {}", s.items.len() - mine),
        ),
        (
            "MCP",
            GREEN,
            s.mcp.len(),
            format!("직접 {} · ⊕ {mcp_plugin}", s.mcp.len() - mcp_plugin),
        ),
        (
            "Hooks",
            YELLOW,
            s.hooks.len(),
            format!("이벤트 {}", events.len()),
        ),
    ];
    let areas = Layout::horizontal([Constraint::Ratio(1, 4); 4])
        .spacing(1)
        .split(area);
    for ((title, color, n, sub), a) in cards.into_iter().zip(areas.iter()) {
        let text = vec![
            Line::styled(n.to_string(), bold(TEXT)),
            Line::styled(sub, fg(MUTED)),
        ];
        frame.render_widget(Paragraph::new(text).block(panel(title, color)), *a);
    }
}

fn draw_chain(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let w = area.width.saturating_sub(2);
    let mut lines = Vec::new();
    for (i, m) in s.memory.iter().enumerate() {
        let path_color = if m.exists { TEXT } else { DIM };
        let right = if m.exists {
            vec![
                Span::styled("● ", fg(GREEN)),
                Span::styled(
                    format!("{}줄 · ~{} 토큰", m.line_count(), m.approx_tokens()),
                    fg(TEXT),
                ),
            ]
        } else {
            vec![Span::styled("─ 없음", fg(DIM))]
        };
        lines.push(lr(
            vec![
                Span::styled(format!("{} ", i + 1), fg(DIM)),
                badge(&m.source),
                Span::styled(
                    format!(" {}", short_path(&m.path, &s.cwd, &s.home)),
                    fg(path_color),
                ),
            ],
            right,
            w,
        ));
    }

    if let Some(first) = s.memory.iter().find(|m| m.exists) {
        lines.push(Line::default());
        lines.push(Line::styled(
            format!("미리보기 ─ {}", tilde(&first.path, &s.home)),
            fg(MUTED),
        ));
        let room = area.height.saturating_sub(lines.len() as u16 + 2) as usize;
        lines.extend(md_lines(&first.content, false).into_iter().take(room));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(
                "CLAUDE.md 로드 순서 · 이 폴더에서 Claude 가 읽는 것",
                ACCENT,
            )),
        area,
    );
}

fn draw_warnings(frame: &mut Frame, area: Rect, app: &App) {
    let lines: Vec<Line> = if app.snap.warnings.is_empty() {
        vec![Line::styled("✓ 눈에 띄는 문제 없음", fg(GREEN))]
    } else {
        app.snap
            .warnings
            .iter()
            .map(|w| {
                Line::from(vec![
                    Span::styled("▲ ", fg(YELLOW)),
                    Span::styled(w.clone(), fg(TEXT)),
                ])
            })
            .collect()
    };
    let title = format!("확인할 것 {}", app.snap.warnings.len());
    frame.render_widget(Paragraph::new(lines).block(panel(title, RED)), area);
}
