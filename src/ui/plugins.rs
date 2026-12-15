//! 3 · Plugins: [설치됨 · 찾아보기 · 마켓플레이스] 세 화면과 아래쪽 작업 기록.

use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};

use super::common_lists::{dot_or, kv};
use super::theme::*;
use super::{bold, fg, panel, tilde};
use crate::actions::plugins::{View, component_lines, is_installed, new_version};
use crate::app::App;
use crate::jobs::JobState;
use crate::marketplace::{self, SCOPES};
use crate::model::Source;

// ── 3 · Plugins ───────────────────────────────────────────

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let log_h = app.jobs.list().len().clamp(1, 5) as u16 + 2;
    let [switch, body, log] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(log_h),
    ])
    .areas(area);
    draw_switch(frame, switch, app);
    match app.plugins.view {
        View::Installed => draw_installed(frame, body, app),
        View::Browse => draw_browse(frame, body, app),
        View::Markets => draw_markets(frame, body, app),
    }
    draw_jobs(frame, log, app);
    if let Some(i) = app.plugins.scope_pick {
        draw_scope_pick(frame, i, app);
    }
    if app.plugins.adding.is_some() {
        draw_add_form(frame, app);
    }
}

fn draw_switch(frame: &mut Frame, area: Rect, app: &App) {
    let seg = |text: &str, on: bool| {
        if on {
            Span::styled(
                format!(" {text} "),
                Style::new().bg(BLUE).fg(INK).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!(" {text} "), fg(MUTED))
        }
    };
    let view = app.plugins.view;
    let spans = vec![
        seg(
            &format!("설치됨 {}", app.snap.plugins.len()),
            view == View::Installed,
        ),
        Span::styled("·", fg(DIM)),
        seg("찾아보기", view == View::Browse),
        Span::styled("·", fg(DIM)),
        seg("마켓플레이스", view == View::Markets),
        Span::styled("   tab 으로 전환", fg(DIM)),
    ];
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_browse(frame: &mut Frame, area: Rect, app: &App) {
    let st = &app.plugins;
    let visible = st.visible();
    let [list, detail] = Layout::horizontal([Constraint::Min(40), Constraint::Length(52)])
        .spacing(1)
        .areas(area);

    let header = Row::new(["", "이름", "마켓플레이스", "분류", "훅", "MCP"]).style(fg(MUTED));
    let rows: Vec<Row> = visible
        .iter()
        .map(|p| {
            let installed = is_installed(app, &p.id());
            let c = &p.components;
            Row::new(vec![
                Cell::from(if installed {
                    Span::styled("✓", fg(GREEN))
                } else {
                    Span::raw(" ")
                }),
                Cell::from(Span::styled(
                    p.name.clone(),
                    fg(if installed { GREEN } else { TEXT }),
                )),
                Cell::from(Span::styled(p.market.clone(), fg(MUTED))),
                Cell::from(Span::styled(p.category.clone(), fg(PURPLE))),
                Cell::from(match c.hooks {
                    Some(true) => Span::styled("✓", fg(YELLOW)),
                    Some(false) => Span::styled("·", fg(DIM)),
                    None => Span::styled("?", fg(DIM)),
                }),
                match &c.mcp {
                    Some(m) => dot_or(m.len()),
                    None => Cell::from(Span::styled("?", fg(DIM))),
                },
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(1),
        Constraint::Min(18),
        Constraint::Length(24),
        Constraint::Length(13),
        Constraint::Length(3),
        Constraint::Length(4),
    ];
    let mut title = format!("찾아보기 {}/{}", visible.len(), st.catalog.plugins.len());
    if st.typing || !st.filter.is_empty() {
        title.push_str(&format!(
            " · / {}{}",
            st.filter,
            if st.typing { "▏" } else { "" }
        ));
    }
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel(title, BLUE))
        .row_highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ");
    let mut state = TableState::default().with_selected(if visible.is_empty() {
        None
    } else {
        Some(st.sel)
    });
    frame.render_stateful_widget(table, list, &mut state);

    let mut info: Vec<Line> = Vec::new();
    match st.selected() {
        Some(p) => {
            info.push(kv("ID", p.id()));
            info.push(kv(
                "상태",
                if is_installed(app, &p.id()) {
                    "설치됨"
                } else {
                    "설치 안 됨"
                },
            ));
            info.push(kv("분류", p.category.clone()));
            if let Some(v) = &p.version {
                info.push(kv("버전", v.clone()));
            }
            info.push(kv("출처", p.source_text.clone()));
            if let Some(dir) = &p.local_dir {
                info.push(kv("폴더", tilde(dir, &app.snap.home)));
            }
            info.push(Line::default());
            info.extend(component_lines(p));
            info.push(Line::default());
            info.push(Line::styled(p.description.clone(), fg(TEXT)));
            info.push(Line::default());
            info.push(Line::styled("⏎ 범위를 고르고 설치", fg(DIM)));
        }
        None if st.catalog.plugins.is_empty() => {
            info.push(Line::styled(
                "알려진 마켓플레이스가 없거나 읽지 못했어요.",
                fg(MUTED),
            ));
            info.push(Line::styled(
                "claude plugin marketplace add <source> 로 추가할 수 있어요.",
                fg(DIM),
            ));
        }
        None => info.push(Line::styled("필터에 맞는 플러그인이 없어요", fg(MUTED))),
    }
    for w in &st.catalog.warnings {
        info.push(Line::styled(format!("⚠ {w}"), fg(YELLOW)));
    }
    let name = st.selected().map(|p| p.name.clone()).unwrap_or_default();
    frame.render_widget(
        Paragraph::new(info)
            .wrap(Wrap { trim: false })
            .block(panel(name, TEXT)),
        detail,
    );
}

fn draw_markets(frame: &mut Frame, area: Rect, app: &App) {
    let st = &app.plugins;
    let table_h = (st.markets.len() as u16 + 3)
        .min(area.height.saturating_sub(8))
        .max(4);
    let [top, bottom] =
        Layout::vertical([Constraint::Length(table_h), Constraint::Min(0)]).areas(area);

    let installed = |name: &str| {
        app.snap
            .plugins
            .iter()
            .filter(|p| p.marketplace == name)
            .count()
    };
    let header =
        Row::new(["이름", "출처", "플러그인", "설치함", "마지막 업데이트"]).style(fg(MUTED));
    let rows: Vec<Row> = st
        .markets
        .iter()
        .map(|m| {
            Row::new(vec![
                Cell::from(m.name.clone()),
                Cell::from(Span::styled(m.source_text.clone(), fg(MUTED))),
                match m.plugins {
                    Some(n) => Cell::from(n.to_string()),
                    None => Cell::from(Span::styled("?", fg(YELLOW))),
                },
                dot_or(installed(&m.name)),
                Cell::from(Span::styled(
                    m.last_updated
                        .get(..10)
                        .unwrap_or(&m.last_updated)
                        .to_string(),
                    fg(MUTED),
                )),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(26),
        Constraint::Min(30),
        Constraint::Length(9),
        Constraint::Length(7),
        Constraint::Length(16),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel(format!("마켓플레이스 {}", st.markets.len()), BLUE))
        .row_highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ");
    let mut state = TableState::default().with_selected(Some(st.market_sel));
    frame.render_stateful_widget(table, top, &mut state);

    let mut info = Vec::new();
    match st.markets.get(st.market_sel) {
        Some(m) => {
            info.push(kv("출처", m.source_text.clone()));
            info.push(kv("받은 곳", tilde(&m.location, &app.snap.home)));
            let declared: Vec<Span> = app
                .snap
                .settings
                .iter()
                .find(|s| s.key == "extraKnownMarketplaces")
                .map(|s| {
                    s.layers
                        .iter()
                        .filter(|(_, v)| v.get(&m.name).is_some())
                        .map(|(src, _)| super::badge(src))
                        .collect()
                })
                .unwrap_or_default();
            let mut line = vec![Span::styled(super::pad("선언", 8), fg(MUTED))];
            if declared.is_empty() {
                line.push(Span::styled(
                    "settings 에 선언 없음 (claude 가 기억하는 마켓)",
                    fg(DIM),
                ));
            } else {
                line.extend(declared);
                line.push(Span::styled("  extraKnownMarketplaces", fg(DIM)));
            }
            info.push(Line::from(line));
            if m.plugins.is_none() {
                info.push(Line::styled(
                    "⚠ marketplace.json 을 읽지 못했어요 — U 로 다시 받아 보세요.",
                    fg(YELLOW),
                ));
            }
        }
        None => info.push(Line::styled(
            "등록된 마켓플레이스가 없어요. a 로 추가하세요.",
            fg(DIM),
        )),
    }
    info.push(Line::default());
    info.push(Line::styled(
        "a 추가 (owner/repo · https://… · 경로) · U 업데이트 · R 모두 업데이트 · x 제거",
        fg(DIM),
    ));
    let title = st
        .markets
        .get(st.market_sel)
        .map_or("마켓플레이스".to_string(), |m| m.name.clone());
    frame.render_widget(
        Paragraph::new(info)
            .wrap(Wrap { trim: false })
            .block(panel(title, TEXT)),
        bottom,
    );
}

fn draw_add_form(frame: &mut Frame, app: &App) {
    let Some(form) = &app.plugins.adding else {
        return;
    };
    let [row] = Layout::vertical([Constraint::Length(12)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [cell] = Layout::horizontal([Constraint::Length(80.min(frame.area().width))])
        .flex(Flex::Center)
        .areas(row);
    frame.render_widget(Clear, cell);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(BLUE))
        .style(Style::new().bg(BAR_BG))
        .title(Span::styled(" 마켓플레이스 추가 ", bold(BLUE)));
    let scopes: Vec<Span> = SCOPES
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            let style = if i == form.scope {
                Style::new().bg(BLUE).fg(INK).add_modifier(Modifier::BOLD)
            } else {
                fg(MUTED)
            };
            [Span::styled(format!(" {s} "), style), Span::raw(" ")]
        })
        .collect();
    let mut lines = vec![
        Line::from(vec![
            Span::styled(super::pad("출처", 8), fg(MUTED)),
            Span::styled(form.source.clone(), fg(TEXT)),
            Span::styled("▏", fg(BLUE)),
        ]),
        Line::from(
            [Span::styled(super::pad("범위", 8), fg(MUTED))]
                .into_iter()
                .chain(scopes)
                .collect::<Vec<_>>(),
        ),
        Line::styled(
            format!("        {}", marketplace::scope_label(SCOPES[form.scope])),
            fg(DIM),
        ),
        Line::default(),
        Line::styled("예: handpape/team-claude-plugins", fg(DIM)),
        Line::styled(
            "    https://example.com/marketplace.json · ./my-plugins",
            fg(DIM),
        ),
    ];
    if let Some(err) = form.error {
        lines.push(Line::styled(format!("⚠ {err}"), fg(YELLOW)));
    }
    lines.push(Line::default());
    lines.push(Line::styled(
        "⏎ 다음(확인 창) · tab 범위 바꾸기 · esc 취소",
        fg(DIM),
    ));
    frame.render_widget(Paragraph::new(lines).block(block), cell);
}

fn draw_jobs(frame: &mut Frame, area: Rect, app: &App) {
    let jobs = app.jobs.list();
    let room = area.height.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = jobs
        .iter()
        .rev()
        .take(room)
        .map(|j| {
            let secs = Instant::now().duration_since(j.started).as_secs();
            let (mark, color, tail) = match &j.state {
                JobState::Running => ("⠋".to_string(), YELLOW, format!("실행 중 {secs}s")),
                JobState::Done => ("✓".to_string(), GREEN, last_line(&j.output)),
                JobState::Failed(why) => ("✗".to_string(), RED, {
                    let out = last_line(&j.output);
                    if out.is_empty() { why.clone() } else { out }
                }),
            };
            Line::from(vec![
                Span::styled(format!("{mark} "), bold(color)),
                Span::styled(format!("{:<18} ", j.label), fg(TEXT)),
                Span::styled(format!("$ {}  ", j.command_line()), fg(MUTED)),
                Span::styled(
                    tail,
                    fg(if matches!(j.state, JobState::Failed(_)) {
                        RED
                    } else {
                        DIM
                    }),
                ),
            ])
        })
        .collect();
    if lines.is_empty() {
        lines.push(Line::styled(
            "아직 실행한 명령이 없어요. 끝나면 목록을 자동으로 다시 읽어요.",
            fg(DIM),
        ));
    }
    let running = app.jobs.running();
    let title = if running > 0 {
        format!("작업 기록 · 실행 중 {running}")
    } else {
        "작업 기록".into()
    };
    frame.render_widget(Paragraph::new(lines).block(panel(title, YELLOW)), area);
}

fn last_line(out: &str) -> String {
    out.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn draw_scope_pick(frame: &mut Frame, sel: usize, app: &App) {
    let name = app.plugins.selected().map(|p| p.id()).unwrap_or_default();
    let h = SCOPES.len() as u16 + 4;
    let [row] = Layout::vertical([Constraint::Length(h)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [cell] = Layout::horizontal([Constraint::Length(64.min(frame.area().width))])
        .flex(Flex::Center)
        .areas(row);
    frame.render_widget(Clear, cell);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(BLUE))
        .style(Style::new().bg(BAR_BG))
        .title(Span::styled(format!(" 설치 범위 · {name} "), bold(BLUE)));
    let mut lines: Vec<Line> = SCOPES
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let key = &s[..1];
            let style = if i == sel {
                Style::new().bg(SEL_BG).fg(TEXT)
            } else {
                fg(TEXT)
            };
            Line::from(vec![
                Span::styled(if i == sel { "▸ " } else { "  " }, fg(BLUE)),
                Span::styled(format!("{key} "), fg(YELLOW)),
                Span::styled(format!("{s:<8}"), style.add_modifier(Modifier::BOLD)),
                Span::styled(marketplace::scope_label(s), style),
            ])
        })
        .collect();
    lines.push(Line::default());
    lines.push(Line::styled("j/k 고르기 · ⏎ 다음 · esc 취소", fg(DIM)));
    frame.render_widget(Paragraph::new(lines).block(block), cell);
}

fn draw_installed(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let table_h = s.plugins.len() as u16 + 3;
    let [top, bottom] =
        Layout::vertical([Constraint::Length(table_h), Constraint::Min(0)]).areas(area);

    let header = Row::new([
        "",
        "이름",
        "마켓플레이스",
        "버전",
        "skill",
        "cmd",
        "agent",
        "hook",
        "MCP",
    ])
    .style(fg(MUTED));
    let rows: Vec<Row> = s
        .plugins
        .iter()
        .map(|p| {
            Row::new(vec![
                Cell::from(Span::styled(
                    if p.enabled { "●" } else { "○" },
                    fg(if p.enabled { GREEN } else { DIM }),
                )),
                Cell::from(p.name.clone()),
                Cell::from(Span::styled(p.marketplace.clone(), fg(MUTED))),
                Cell::from(match new_version(app, p) {
                    Some(v) => Line::from(vec![
                        Span::raw(p.version.clone()),
                        Span::styled(format!(" ↑{v}"), bold(YELLOW)),
                    ]),
                    None => Line::raw(p.version.clone()),
                }),
                dot_or(p.skills),
                dot_or(p.commands),
                dot_or(p.agents),
                Cell::from(if p.has_hooks {
                    Span::styled("✓", fg(YELLOW))
                } else {
                    Span::styled("·", fg(DIM))
                }),
                Cell::from(if p.mcp.is_empty() {
                    Span::styled("·", fg(DIM))
                } else {
                    Span::raw(p.mcp.join(","))
                }),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(2),
        Constraint::Length(22),
        Constraint::Length(26),
        Constraint::Length(17),
        Constraint::Length(6),
        Constraint::Length(5),
        Constraint::Length(6),
        Constraint::Length(5),
        Constraint::Min(6),
    ];
    let enabled = s.plugins.iter().filter(|p| p.enabled).count();
    let newer = s
        .plugins
        .iter()
        .filter(|p| new_version(app, p).is_some())
        .count();
    let mut title = format!("설치된 플러그인 {} · 켜짐 {enabled}", s.plugins.len());
    if newer > 0 {
        title.push_str(&format!(" · ↑ 새 버전 {newer} (U · A 로 업데이트)"));
    }
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel(title, BLUE))
        .row_highlight_style(Style::new().bg(SEL_BG))
        .highlight_symbol("▸ ");
    let mut state = TableState::default().with_selected(Some(app.selected()));
    frame.render_stateful_widget(table, top, &mut state);

    let Some(p) = s.plugins.get(app.selected()) else {
        return;
    };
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
        let why = if p.enabled {
            "스킬 · 명령 · 에이전트 없음"
        } else {
            "꺼진 플러그인은 구성 요소를 읽지 않아요"
        };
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
        kv(
            "버전",
            match new_version(app, p) {
                Some(v) => format!("{} → 새 버전 {v} (U 로 업데이트)", p.version),
                None => p.version.clone(),
            },
        ),
        kv("경로", tilde(&p.path, &s.home)),
        kv(
            "MCP",
            if p.mcp.is_empty() {
                "없음".into()
            } else {
                p.mcp.join(", ")
            },
        ),
        kv(
            "훅",
            if p.has_hooks {
                "있음 (hooks/hooks.json)"
            } else {
                "없음"
            },
        ),
        Line::default(),
    ];
    info.push(Line::styled(
        p.description
            .clone()
            .unwrap_or_else(|| "(plugin.json 에 설명 없음)".into()),
        fg(MUTED),
    ));
    frame.render_widget(
        Paragraph::new(info)
            .wrap(Wrap { trim: false })
            .block(panel(p.name.clone(), TEXT)),
        detail,
    );
}
