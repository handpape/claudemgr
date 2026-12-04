//! 4 · Skills · Commands · Agents.

use std::fs;

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, ListItem, ListState, Paragraph, Wrap};

use super::common_lists::{kv, selectable_list};
use super::theme::*;
use super::{badge, bold, fg, lr, md_lines, pad, panel, short_path, source_color, tilde};
use crate::actions::items::{self as act, Field, Filter, Form, FormMode, KINDS, Scope};
use crate::app::App;

// ── 4 · Skills · Commands · Agents ────────────────────────

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let s = &app.snap;
    let [left, right] = Layout::horizontal([Constraint::Percentage(45), Constraint::Min(0)])
        .spacing(1)
        .areas(area);
    let [filter_row, left] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(left);
    draw_filter(frame, filter_row, app);

    let visible = act::visible(app);
    let sel = app.selected().min(visible.len().saturating_sub(1));
    let w = left.width.saturating_sub(4);
    let list: Vec<ListItem> = visible
        .iter()
        .filter_map(|&i| s.items.get(i))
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
    let title = match app.items_ui.filter {
        Filter::All => format!("Skills · Commands · Agents {}", visible.len()),
        f => format!(
            "Skills · Commands · Agents {} / {} ({})",
            visible.len(),
            s.items.len(),
            f.label()
        ),
    };
    let list = selectable_list(list, title, PURPLE);
    let mut state = ListState::default().with_selected((!visible.is_empty()).then_some(sel));
    frame.render_stateful_widget(list, left, &mut state);

    if let Some(it) = visible.get(sel).and_then(|&i| s.items.get(i)) {
        let mut lines = vec![
            Line::from(vec![
                Span::styled(pad("출처", 8), fg(MUTED)),
                badge(&it.source),
                Span::raw(format!(" {}", it.source.label())),
            ]),
            kv("파일", tilde(&it.path, &s.home)),
            kv(
                "설명",
                it.description.clone().unwrap_or_else(|| "(없음)".into()),
            ),
        ];
        if it.source.is_plugin() {
            lines.push(Line::styled(
                "플러그인 항목: c 로 내 범위에 복제할 수 있어요",
                fg(DIM),
            ));
        }
        lines.extend([Line::default(), Line::styled("───── 본문 ─────", fg(DIM))]);
        let content = fs::read_to_string(&it.path).unwrap_or_default();
        lines.extend(md_lines(&content, false));
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .scroll((app.scroll[app.tab], 0))
                .block(panel(it.name.clone(), TEXT)),
            right,
        );
    } else {
        frame.render_widget(
            Paragraph::new(Line::styled(
                "항목이 없어요. n 으로 새로 만들 수 있어요",
                fg(MUTED),
            ))
            .block(panel("", TEXT)),
            right,
        );
    }

    if let (Some(form), None) = (&app.items_ui.form, &app.modal) {
        draw_form(frame, app, form);
    }
}

fn draw_filter(frame: &mut Frame, area: Rect, app: &App) {
    let mut spans = vec![Span::styled(" s ", fg(DIM))];
    for f in Filter::ALL {
        let n = app
            .snap
            .items
            .iter()
            .filter(|i| f.matches(&i.source))
            .count();
        let text = format!(" {} {n} ", f.label());
        spans.push(if f == app.items_ui.filter {
            Span::styled(
                text,
                Style::new().bg(PURPLE).fg(INK).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(text, fg(MUTED))
        });
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

// ── 새로 만들기 · 복제 폼 ─────────────────────────────────

fn draw_form(frame: &mut Frame, app: &App, form: &Form) {
    let (cwd, home) = (&app.cwd, &app.snap.home);
    let content = form.content();
    let mut lines: Vec<Line<'static>> = Vec::new();

    if let FormMode::Copy { src } = &form.mode {
        lines.push(Line::from(vec![
            Span::styled(pad("원본", 7), fg(MUTED)),
            badge(&src.source),
            Span::styled(
                format!(
                    " {}",
                    short_path(&act::unit_of(src.kind, &src.path), cwd, home)
                ),
                fg(TEXT),
            ),
        ]));
    }
    for &field in form.fields() {
        let focused = form.focus == field;
        let mut spans = vec![
            Span::styled(if focused { "▸ " } else { "  " }, bold(ACCENT)),
            Span::styled(
                pad(field.label(), 5),
                if focused { bold(TEXT) } else { fg(MUTED) },
            ),
        ];
        match field {
            Field::Kind => {
                for k in KINDS {
                    spans.push(choice(act::kind_word(k), k == form.kind, focused));
                    spans.push(Span::raw(" "));
                }
            }
            Field::Scope => {
                for sc in [Scope::Global, Scope::Project] {
                    let root = short_path(&sc.root(cwd, home), cwd, home);
                    let text = format!("{} {root}/…", sc.badge());
                    let style = if sc == form.scope {
                        Style::new()
                            .bg(source_color(&sc.source()))
                            .fg(INK)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        fg(DIM)
                    };
                    spans.push(Span::styled(format!(" {text} "), style));
                    spans.push(Span::raw(" "));
                }
            }
            Field::Name | Field::Desc => {
                let value = if field == Field::Name {
                    &form.name
                } else {
                    &form.desc
                };
                if value.is_empty() && !focused {
                    let hint = if field == Field::Name {
                        "(필수)"
                    } else {
                        "(나중에 채워도 돼요)"
                    };
                    spans.push(Span::styled(hint, fg(DIM)));
                } else {
                    spans.push(Span::styled(value.clone(), fg(TEXT)));
                }
                if focused {
                    spans.push(Span::styled("▏", bold(ACCENT)));
                }
            }
        }
        lines.push(Line::from(spans));
    }

    lines.push(Line::default());
    let path_label = match form.mode {
        FormMode::New => "만들 경로",
        FormMode::Copy { .. } => "복사할 곳",
    };
    let target = if form.name.is_empty() {
        "…".to_string()
    } else {
        short_path(&form.target_file(cwd, home), cwd, home)
    };
    lines.push(Line::from(vec![
        Span::styled(pad(path_label, 10), fg(MUTED)),
        Span::styled(target, fg(BLUE)),
    ]));
    lines.push(Line::styled("───── frontmatter ─────", fg(DIM)));
    let fm = act::front_matter_block(&content);
    if fm.is_empty() {
        lines.push(Line::styled("(frontmatter 없음)", fg(DIM)));
    }
    lines.extend(fm.into_iter().map(|l| Line::styled(l, fg(GREEN))));
    lines.push(Line::default());
    lines.push(match form.error(cwd, home) {
        Some(why) => Line::styled(format!("⚠ {why}"), fg(RED)),
        None => Line::styled("✓ enter 로 확인 창을 띄워요", fg(GREEN)),
    });

    let title = match &form.mode {
        FormMode::New => " 새로 만들기 ".to_string(),
        FormMode::Copy { src } => format!(" 복제: {} ", src.name),
    };
    let area = centered(frame.area(), 84, lines.len() as u16 + 4);
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(ACCENT))
        .style(Style::new().bg(BAR_BG))
        .title(Span::styled(title, bold(ACCENT)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [body, keys] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    let mut key_spans = Vec::new();
    for (k, label) in [
        ("tab", "칸 이동"),
        ("←/→", "고르기"),
        ("enter", "확인"),
        ("esc", "닫기"),
    ] {
        key_spans.push(Span::styled(
            format!(" {k} "),
            Style::new().bg(BORDER).fg(TEXT),
        ));
        key_spans.push(Span::styled(format!(" {label}  "), fg(MUTED)));
    }
    frame.render_widget(Paragraph::new(Line::from(key_spans)), keys);
}

fn choice(text: &str, on: bool, focused: bool) -> Span<'static> {
    let style = match (on, focused) {
        (true, true) => Style::new().bg(ACCENT).fg(INK).add_modifier(Modifier::BOLD),
        (true, false) => Style::new().bg(BORDER).fg(TEXT),
        _ => fg(DIM),
    };
    Span::styled(format!(" {text} "), style)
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
