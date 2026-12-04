//! 6 · 최종 Settings 와 Hooks.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, ListState, Paragraph, Wrap};
use serde_json::Value;

use super::common_lists::selectable_list;
use super::theme::*;
use super::{badge, bold, fg, lr, panel, tilde};
use crate::app::App;
use crate::merge::{self, Seg};
use crate::model::{Setting, Source};

// ── 6 · Settings · Hooks ──────────────────────────────────

fn summary(v: &Value) -> String {
    match v {
        Value::Null => "(무시됨)".into(),
        Value::Object(o) => format!("{{{} 키}}", o.len()),
        Value::Array(a) => format!("[{} 항목]", a.len()),
        other => {
            let s = other.to_string();
            if s.chars().count() > 40 {
                format!("{}…", s.chars().take(40).collect::<String>())
            } else {
                s
            }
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
                    Span::styled(if st.notes.is_empty() { "  " } else { "⚑ " }, fg(YELLOW)),
                    Span::styled(format!("{:<24}", st.key), fg(TEXT)),
                    Span::styled(summary(&st.value), fg(MUTED)),
                ],
                badges(st.sources()),
                w,
            ))
        })
        .collect();
    let list = selectable_list(
        list,
        format!("최종 적용 값 · {} 키", s.settings.len()),
        ACCENT,
    );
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
                vec![
                    badge(&f.source),
                    Span::styled(format!(" {}", tilde(&f.path, &s.home)), fg(color)),
                ],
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
        let vw = value_area.width.saturating_sub(2);
        let mut lines = vec![Line::from(
            [Span::styled("정의한 범위 ", fg(MUTED))]
                .into_iter()
                .chain(badges(st.sources()))
                .collect::<Vec<_>>(),
        )];
        for note in rule_notes(st) {
            lines.push(Line::styled(format!("· {note}"), fg(DIM)));
        }
        for note in &st.notes {
            lines.push(Line::styled(format!("⚑ {note}"), fg(YELLOW)));
        }
        lines.push(Line::default());
        if st.value.is_null() {
            lines.push(Line::styled(
                "(적용되는 값 없음 — 모든 범위의 값이 무시돼요)",
                fg(DIM),
            ));
        } else {
            tree(&st.value, &mut Vec::new(), 0, st, vw, &mut lines);
        }
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .scroll((app.scroll[app.tab], 0))
                .block(panel(st.key.clone(), TEXT)),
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
        let matcher = h
            .matcher
            .as_deref()
            .map(|m| format!("[{m}] "))
            .unwrap_or_default();
        lines.push(lr(
            vec![Span::styled(
                format!(
                    "  └ {matcher}{}",
                    tilde(std::path::Path::new(&h.command), &s.home)
                ),
                fg(TEXT),
            )],
            vec![badge(&h.source)],
            hw,
        ));
    }
    if lines.is_empty() {
        lines.push(Line::styled("등록된 훅이 없어요", fg(DIM)));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(format!("Hooks {}", s.hooks.len()), YELLOW)),
        hooks_area,
    );
}

/// 여러 범위 배지를 `[G]+[P]` 처럼 잇는다.
fn badges<'a>(sources: impl Iterator<Item = &'a Source>) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, s) in sources.enumerate() {
        if i > 0 {
            out.push(Span::styled("+", fg(DIM)));
        }
        out.push(badge(s));
    }
    out
}

/// 이 키에 적용되는 합치기 규칙을 짧게.
fn rule_notes(st: &Setting) -> Vec<&'static str> {
    let mut notes = Vec::new();
    match st.key.as_str() {
        "fallbackModel" | "modelPicker" => {
            notes.push("값 전체를 우선순위가 가장 높은 범위에서 가져와요")
        }
        "availableModels" => {
            notes.push("관리 정책에 있으면 그 목록만, 아니면 범위별 목록을 합쳐요")
        }
        "permissions" => {
            notes.push("목록(allow · ask · deny …)은 모든 범위의 항목을 합쳐요");
            notes.push("deny → ask → allow 순서로 보고, 어느 범위의 deny 든 allow 보다 먼저예요");
            let project_allow = st.layers.iter().any(|(s, v)| {
                *s == Source::Project
                    && v.get("allow")
                        .is_some_and(|a| a.as_array().is_some_and(|a| !a.is_empty()))
            });
            if project_allow {
                notes.push("프로젝트 settings.json 의 allow 는 폴더를 신뢰한 뒤에만 적용돼요");
            }
        }
        "env" | "hooks" | "enabledPlugins" => {
            notes.push("키 단위로 합쳐 보여 줘요 (공식 문서에 합치기 방식 명시 없음)");
            if st.key == "env"
                && st
                    .layers
                    .iter()
                    .any(|(s, _)| matches!(s, Source::Project | Source::Local))
            {
                notes.push("프로젝트 · 로컬의 env 는 폴더를 신뢰한 뒤에 적용돼요");
            }
        }
        _ if st.layers.len() > 1 => {
            notes.push("목록은 합치고, 단일 값은 우선순위가 높은 범위가 이겨요")
        }
        _ => {}
    }
    notes
}

fn is_leaf(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => true,
    }
}

/// 합친 값을 들여쓴 트리로, 줄마다 어느 범위에서 왔는지 배지를 붙인다.
fn tree(
    v: &Value,
    path: &mut Vec<Seg>,
    depth: usize,
    st: &Setting,
    width: u16,
    out: &mut Vec<Line<'static>>,
) {
    let indent = "  ".repeat(depth);
    match v {
        Value::Object(o) if !o.is_empty() => {
            for (k, child) in o {
                path.push(Seg::Key(k.clone()));
                if is_leaf(child) {
                    leaf(&format!("{indent}{k}: "), child, path, st, width, out);
                } else {
                    out.push(Line::styled(format!("{indent}{k}:"), fg(MUTED)));
                    tree(child, path, depth + 1, st, width, out);
                }
                path.pop();
            }
        }
        Value::Array(a) if !a.is_empty() => {
            for (i, item) in a.iter().enumerate() {
                path.push(Seg::Index(i));
                leaf(&format!("{indent}- "), item, path, st, width, out);
                path.pop();
            }
        }
        _ => leaf(&indent, v, path, st, width, out),
    }
}

fn leaf(
    prefix: &str,
    v: &Value,
    path: &[Seg],
    st: &Setting,
    width: u16,
    out: &mut Vec<Line<'static>>,
) {
    let secret = st.key == "env" && v.is_string();
    let text = if secret {
        "••••".to_string()
    } else {
        v.to_string()
    };
    let origin = merge::origin(&st.layers, path, v);
    let mut right = badges(origin.from.iter());
    if !origin.overridden.is_empty() {
        right.push(Span::styled("  덮어씀 ", fg(DIM)));
        right.extend(badges(origin.overridden.iter()));
    }
    out.push(lr(
        vec![Span::styled(format!("{prefix}{text}"), fg(TEXT))],
        right,
        width,
    ));
}
