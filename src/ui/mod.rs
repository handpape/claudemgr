//! 화면 그리기. 레이아웃: 위 탭 줄 · 가운데 탭 본문 · 아래 키 안내.

mod common_lists;
pub mod diff;
mod items;
mod mcp;
mod memory;
mod modal;
mod overview;
mod plugins;
mod settings;

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::{self, App, TABS};
use crate::model::Source;

pub mod theme {
    use ratatui::style::Color;
    pub const ACCENT: Color = Color::Rgb(0xe0, 0x8a, 0x5e);
    pub const BLUE: Color = Color::Rgb(0x6c, 0xb6, 0xff);
    pub const GREEN: Color = Color::Rgb(0x7e, 0xe7, 0x87);
    pub const YELLOW: Color = Color::Rgb(0xe3, 0xb3, 0x41);
    pub const PURPLE: Color = Color::Rgb(0xc3, 0x9b, 0xff);
    pub const RED: Color = Color::Rgb(0xff, 0x7b, 0x72);
    pub const TEXT: Color = Color::Rgb(0xd4, 0xd8, 0xe0);
    pub const MUTED: Color = Color::Rgb(0x8b, 0x93, 0xa3);
    pub const DIM: Color = Color::Rgb(0x5d, 0x64, 0x72);
    pub const BORDER: Color = Color::Rgb(0x39, 0x40, 0x4d);
    pub const SEL_BG: Color = Color::Rgb(0x23, 0x28, 0x34);
    pub const BAR_BG: Color = Color::Rgb(0x1a, 0x1d, 0x24);
    pub const INK: Color = Color::Rgb(0x0e, 0x10, 0x14);
}

use theme::*;

pub fn draw(frame: &mut Frame, app: &App) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_header(frame, header, app);
    let body = body.inner(ratatui::layout::Margin::new(1, 0));
    match app.tab {
        app::TAB_OVERVIEW => overview::draw(frame, body, app),
        app::TAB_MEMORY => memory::draw(frame, body, app),
        app::TAB_PLUGINS => plugins::draw(frame, body, app),
        app::TAB_ITEMS => items::draw(frame, body, app),
        app::TAB_MCP => mcp::draw(frame, body, app),
        _ => settings::draw(frame, body, app),
    }
    draw_footer(frame, footer, app);
    if let Some(modal) = &app.modal {
        modal::draw(frame, modal);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let mut spans = vec![
        Span::styled(" ◆ claudemgr ", bold(ACCENT)),
        Span::styled("│ ", fg(DIM)),
    ];
    for (i, title) in TABS.iter().enumerate() {
        let text = format!(" {} {title} ", i + 1);
        spans.push(if i == app.tab {
            Span::styled(
                text,
                Style::new().bg(ACCENT).fg(INK).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(text, fg(TEXT))
        });
    }
    let right = vec![Span::styled(
        format!("{} ", tilde(&app.cwd, &app.snap.home)),
        fg(MUTED),
    )];
    frame.render_widget(Paragraph::new(lr(spans, right, area.width)), area);
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let editing = app.memory_editor.is_some();
    let mut keys: Vec<(&str, &str)> = if editing {
        Vec::new()
    } else {
        vec![("1-6", "탭")]
    };
    if app.tab != app::TAB_OVERVIEW && !editing {
        keys.extend([("j/k", "이동"), ("J/K", "스크롤")]);
    }
    if matches!(
        app.tab,
        app::TAB_MEMORY | app::TAB_ITEMS | app::TAB_SETTINGS
    ) && !editing
    {
        keys.push(("e", "$EDITOR"));
    }
    keys.extend(crate::actions::hints(app));
    if !app.history.is_empty() {
        keys.push(("u", "되돌리기"));
    }
    let mut left = vec![Span::raw(" ")];
    for (k, label) in keys {
        left.push(Span::styled(
            format!(" {k} "),
            Style::new().bg(BORDER).fg(TEXT),
        ));
        left.push(Span::styled(format!(" {label}  "), fg(MUTED)));
    }
    let running = app.jobs.running();
    let right = match &app.status {
        None if running > 0 => vec![Span::styled(format!("⠋ 실행 중 {running} "), fg(YELLOW))],
        Some(msg) => vec![Span::styled(format!("{msg} "), fg(YELLOW))],
        None if editing => Vec::new(),
        None => vec![
            Span::styled(" q ", Style::new().bg(BORDER).fg(TEXT)),
            Span::styled(" 종료 ", fg(MUTED)),
        ],
    };
    frame.render_widget(
        Paragraph::new(lr(left, right, area.width)).style(Style::new().bg(BAR_BG)),
        area,
    );
}

// ── 공용 도우미 ───────────────────────────────────────────

pub fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

pub fn bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(Modifier::BOLD)
}

/// ratatui Block: 둥근 테두리 + 왼쪽 위 제목. 시안의 상자 모양.
pub fn panel(title: impl Into<String>, color: Color) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(BORDER))
        .title(Span::styled(format!(" {} ", title.into()), bold(color)))
}

pub fn source_color(s: &Source) -> Color {
    match s {
        Source::Managed => RED,
        Source::Global => BLUE,
        Source::Parent | Source::Project => YELLOW,
        Source::Local => GREEN,
        Source::Plugin(_) => PURPLE,
    }
}

pub fn badge(s: &Source) -> Span<'static> {
    Span::styled(s.badge(), fg(source_color(s)))
}

/// 왼쪽 · 오른쪽 정렬을 한 줄에.
pub fn lr(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: u16) -> Line<'static> {
    let lw: usize = left.iter().map(Span::width).sum();
    let rw: usize = right.iter().map(Span::width).sum();
    let pad = (width as usize).saturating_sub(lw + rw).max(1);
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(pad)));
    spans.extend(right);
    Line::from(spans)
}

/// 한글처럼 두 칸 차지하는 글자를 고려해 오른쪽을 공백으로 채운다.
pub fn pad(text: &str, width: usize) -> String {
    let w = Span::raw(text).width();
    format!("{text}{}", " ".repeat(width.saturating_sub(w)))
}

/// 현재 폴더 안이면 `./…`, 홈 안이면 `~/…`.
pub fn short_path(path: &Path, cwd: &Path, home: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(rest) => format!("./{}", rest.display()),
        Err(_) => tilde(path, home),
    }
}

pub fn tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// 아주 가벼운 마크다운 색칠: 제목 · 코드 블록 · `인라인 코드`.
pub fn md_lines(text: &str, numbered: bool) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut in_code = false;
    for (i, raw) in text.lines().enumerate() {
        let mut spans = Vec::new();
        if numbered {
            spans.push(Span::styled(format!("{:>4} ", i + 1), fg(DIM)));
        }
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            spans.push(Span::styled(raw.to_string(), fg(DIM)));
        } else if in_code {
            spans.push(Span::styled(raw.to_string(), fg(GREEN)));
        } else if trimmed.starts_with('#') {
            spans.push(Span::styled(raw.to_string(), bold(ACCENT)));
        } else if trimmed == "---" {
            spans.push(Span::styled(raw.to_string(), fg(DIM)));
        } else {
            for (j, part) in raw.split('`').enumerate() {
                if j % 2 == 1 {
                    spans.push(Span::styled(format!("`{part}`"), fg(GREEN)));
                } else if !part.is_empty() {
                    spans.push(Span::styled(part.to_string(), fg(TEXT)));
                }
            }
        }
        out.push(Line::from(spans));
    }
    out
}
