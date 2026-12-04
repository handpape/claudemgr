//! 6 · 최종 Settings 와 Hooks.


use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, ListState, Paragraph, Wrap};
use serde_json::Value;

use super::theme::*;
use super::{badge, bold, fg, lr, panel, tilde};
use crate::app::App;
use crate::scan::mask_values;
use super::common_lists::selectable_list;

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

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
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
            Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((app.scroll[app.tab], 0)).block(panel(st.key.clone(), TEXT)),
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
