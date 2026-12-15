//! 3 · Plugins 탭의 관리 기능.
//!
//! - 설치됨: `space` 켜기/끄기 · `U` 마켓 받고 업데이트 · `A` 모두 업데이트 · `x` 제거
//!   받아 둔 마켓 사본에 더 높은 버전이 있으면 `↑ 새 버전` 으로 표시한다.
//! - 찾아보기(`tab`): 알려진 마켓플레이스의 플러그인 · `/` 필터 · `⏎` 범위 고르고 설치
//! - 마켓플레이스(`tab`): `a` 추가 · `U` 업데이트 · `R` 모두 업데이트 · `x` 제거
//!
//! 모두 `claude plugin …` 명령을 확인 창에 그대로 보여 준 뒤 `Pending::Run` 으로 실행한다.

use std::collections::HashMap;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};

use crate::app::{Action, App, Pending};
use crate::marketplace::{self, Catalog, Market, MarketPlugin, SCOPES};
use crate::model::Plugin;

/// Plugins 탭 안의 세 화면. `tab` 으로 차례로 바뀐다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Installed,
    Browse,
    Markets,
}

/// 마켓플레이스 추가 입력 창.
#[derive(Default)]
pub struct AddForm {
    pub source: String,
    /// SCOPES 번호
    pub scope: usize,
    pub error: Option<&'static str>,
}

/// Plugins 탭이 기억하는 화면 상태.
#[derive(Default)]
pub struct State {
    pub view: View,
    pub markets: Vec<Market>,
    pub market_sel: usize,
    pub adding: Option<AddForm>,
    pub catalog: Catalog,
    pub filter: String,
    /// `/` 로 필터를 입력하는 중
    pub typing: bool,
    /// 찾아보기 목록(필터 적용 뒤)에서 고른 줄
    pub sel: usize,
    /// 설치 범위를 고르는 중이면 고른 범위의 번호
    pub scope_pick: Option<usize>,
    /// 받아 둔 마켓 사본에 있는 버전: 플러그인 id → 버전
    pub latest: HashMap<String, String>,
}

impl State {
    /// 필터에 맞는 찾아보기 목록. 이름 · 마켓 · 분류 · 설명에서 대소문자 없이 찾는다.
    pub fn visible(&self) -> Vec<&MarketPlugin> {
        let q = self.filter.to_lowercase();
        self.catalog
            .plugins
            .iter()
            .filter(|p| {
                q.is_empty()
                    || [&p.name, &p.market, &p.category, &p.description]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn selected(&self) -> Option<&MarketPlugin> {
        self.visible().get(self.sel).copied()
    }
}

fn claude_dir(app: &App) -> PathBuf {
    app.snap.home.join(".claude")
}

/// 설치된 플러그인에 더 새 버전이 마켓에 있으면 그 버전.
pub fn new_version<'a>(app: &'a App, p: &Plugin) -> Option<&'a str> {
    let latest = app.plugins.latest.get(&p.id)?;
    marketplace::is_newer(&p.version, latest).then_some(latest.as_str())
}

pub fn is_installed(app: &App, id: &str) -> bool {
    app.snap.plugins.iter().any(|p| p.id == id)
}

pub fn on_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    if app.plugins.adding.is_some() {
        add_form_key(app, key);
        return Some(Action::None);
    }
    if app.plugins.scope_pick.is_some() {
        scope_key(app, key);
        return Some(Action::None);
    }
    if app.plugins.typing {
        filter_key(app, key);
        return Some(Action::None);
    }
    if key.code == KeyCode::Tab {
        app.plugins.view = match app.plugins.view {
            View::Installed => View::Browse,
            View::Browse => View::Markets,
            View::Markets => View::Installed,
        };
        refresh(app);
        app.status = None;
        return Some(Action::None);
    }
    match app.plugins.view {
        View::Installed => installed_key(app, key),
        View::Browse => browse_key(app, key),
        View::Markets => markets_key(app, key),
    }
}

/// 지금 화면이 쓰는 마켓 목록 · 카탈로그를 다시 읽는다 (화면 전환, 작업이 끝난 뒤).
pub fn refresh(app: &mut App) {
    app.plugins.latest = marketplace::latest_versions(&marketplace::load_catalog(&claude_dir(app)));
    match app.plugins.view {
        View::Installed => {}
        View::Browse => load_catalog(app),
        View::Markets => {
            app.plugins.markets = marketplace::load_markets(&claude_dir(app));
            let n = app.plugins.markets.len();
            app.plugins.market_sel = app.plugins.market_sel.min(n.saturating_sub(1));
        }
    }
}

pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.plugins.adding.is_some() {
        return vec![("⏎", "추가"), ("tab", "범위"), ("esc", "취소")];
    }
    if app.plugins.view == View::Markets {
        return vec![
            ("tab", "설치됨"),
            ("a", "추가"),
            ("U", "업데이트"),
            ("R", "모두 업데이트"),
            ("x", "제거"),
        ];
    }
    if app.plugins.view == View::Browse {
        vec![
            ("tab", "마켓플레이스"),
            ("/", "필터"),
            ("⏎", "설치"),
            ("esc", "돌아가기"),
        ]
    } else {
        vec![
            ("tab", "찾아보기"),
            ("space", "켜기/끄기"),
            ("U", "마켓 받고 업데이트"),
            ("A", "모두 업데이트"),
            ("x", "제거"),
        ]
    }
}

fn load_catalog(app: &mut App) {
    app.plugins.catalog = marketplace::load_catalog(&claude_dir(app));
    let n = app.plugins.visible().len();
    app.plugins.sel = app.plugins.sel.min(n.saturating_sub(1));
}

// ── 설치됨 ────────────────────────────────────────────────

fn installed_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    let p = app.snap.plugins.get(app.selected())?.clone();
    match key.code {
        KeyCode::Char(' ') => {
            let argv = marketplace::toggle_argv(&p.id, !p.enabled);
            let (title, yes) = if p.enabled {
                ("플러그인 끄기", "끄기")
            } else {
                ("플러그인 켜기", "켜기")
            };
            let mut body = command_lines(&argv);
            body.push(Line::raw(format!(
                "{} 을(를) {}. 범위는 claude 가 알아서 찾아요.",
                p.id,
                if p.enabled { "꺼요" } else { "켜요" }
            )));
            body.push(restart_note());
            app.confirm(
                title,
                body,
                yes,
                Pending::Run {
                    label: format!("{yes} {}", p.name),
                    argv,
                },
            );
        }
        KeyCode::Char('U') => {
            let installs = marketplace::installs(&claude_dir(app));
            let scope =
                marketplace::install_for(&installs, &p.id, &app.cwd).map(|i| i.scope.clone());
            let mut steps = Vec::new();
            if !p.marketplace.is_empty() {
                steps.push(marketplace::market_update_argv(Some(&p.marketplace)));
            }
            steps.push(marketplace::update_argv(&p.id, scope.as_deref()));
            let mut body = steps_lines(&steps);
            body.push(Line::raw(format!(
                "마켓 {} 을(를) 출처에서 다시 받은 뒤 플러그인을 업데이트해요.",
                p.marketplace
            )));
            body.push(Line::raw(match new_version(app, &p) {
                Some(v) => format!("지금 버전: {} → 받아 둔 마켓: {v}", p.version),
                None => format!("지금 버전: {}", p.version),
            }));
            body.push(Line::raw(
                "버전을 올리지 않고 바꾼 플러그인은 업데이트되지 않을 수 있어요.",
            ));
            body.push(restart_note());
            app.confirm(
                "마켓 받고 플러그인 업데이트",
                body,
                "업데이트",
                Pending::RunSteps {
                    label: format!("업데이트 {}", p.name),
                    steps,
                },
            );
        }
        KeyCode::Char('A') => {
            let installs = marketplace::installs(&claude_dir(app));
            let mut steps = vec![marketplace::market_update_argv(None)];
            let mut skipped = Vec::new();
            for q in &app.snap.plugins {
                match marketplace::install_for(&installs, &q.id, &app.cwd) {
                    Some(i) => steps.push(marketplace::update_argv(&q.id, Some(&i.scope))),
                    None => skipped.push(q.id.clone()),
                }
            }
            let mut body = steps_lines(&steps);
            let newer = app
                .snap
                .plugins
                .iter()
                .filter(|q| new_version(app, q).is_some())
                .count();
            body.push(Line::raw(format!(
                "마켓을 모두 다시 받은 뒤 플러그인 {}개를 차례로 업데이트해요. (지금 아는 새 버전 {newer}개)",
                steps.len() - 1
            )));
            if !skipped.is_empty() {
                body.push(Line::raw(format!(
                    "이 폴더에서 보이는 설치 기록이 없어 건너뜀: {}",
                    skipped.join(", ")
                )));
            }
            body.push(restart_note());
            app.confirm(
                "모두 업데이트",
                body,
                "업데이트",
                Pending::RunSteps {
                    label: "모두 업데이트".into(),
                    steps,
                },
            );
        }
        KeyCode::Char('x') => {
            let installs = marketplace::installs(&claude_dir(app));
            let Some(install) = marketplace::install_for(&installs, &p.id, &app.cwd).cloned()
            else {
                app.status = Some(format!(
                    "{} 은(는) 이 폴더에서 보이는 설치 기록이 없어요",
                    p.id
                ));
                return Some(Action::None);
            };
            let argv = marketplace::uninstall_argv(&p.id, &install.scope);
            let mut body = command_lines(&argv);
            body.push(Line::raw(format!(
                "범위: {}",
                marketplace::scope_label(&install.scope)
            )));
            if let Some(project) = &install.project {
                body.push(Line::raw(format!("프로젝트: {}", project.display())));
            }
            body.push(Line::raw(
                "플러그인 데이터 폴더(~/.claude/plugins/data/…)도 함께 지워져요.",
            ));
            app.confirm(
                "플러그인 제거",
                body,
                "제거",
                Pending::Run {
                    label: format!("제거 {}", p.name),
                    argv,
                },
            );
        }
        _ => return None,
    }
    Some(Action::None)
}

// ── 마켓플레이스 ──────────────────────────────────────────

fn markets_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    let n = app.plugins.markets.len();
    let st = &mut app.plugins;
    let clamp = |i: isize| i.clamp(0, n.saturating_sub(1) as isize) as usize;
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => st.market_sel = clamp(st.market_sel as isize + 1),
        KeyCode::Up | KeyCode::Char('k') => st.market_sel = clamp(st.market_sel as isize - 1),
        KeyCode::Esc => st.view = View::Installed,
        KeyCode::Char('a') => st.adding = Some(AddForm::default()),
        KeyCode::Char('R') => {
            let argv = marketplace::market_update_argv(None);
            let mut body = command_lines(&argv);
            body.push(Line::raw(format!(
                "등록된 마켓플레이스 {n}개를 출처에서 다시 받아요."
            )));
            app.confirm(
                "마켓플레이스 모두 업데이트",
                body,
                "업데이트",
                Pending::Run {
                    label: "마켓 모두 업데이트".into(),
                    argv,
                },
            );
        }
        KeyCode::Char('U') => {
            let m = st.markets.get(st.market_sel)?.clone();
            let argv = marketplace::market_update_argv(Some(&m.name));
            let mut body = command_lines(&argv);
            body.push(Line::raw(format!("출처: {}", m.source_text)));
            app.confirm(
                "마켓플레이스 업데이트",
                body,
                "업데이트",
                Pending::Run {
                    label: format!("마켓 업데이트 {}", m.name),
                    argv,
                },
            );
        }
        KeyCode::Char('x') => {
            let m = st.markets.get(st.market_sel)?.clone();
            let argv = marketplace::market_remove_argv(&m.name);
            let mut body = command_lines(&argv);
            body.push(Line::raw(format!("출처: {}", m.source_text)));
            body.push(Line::raw(
                "모든 범위(사용자 · 프로젝트 · 로컬)의 선언에서 지워요.",
            ));
            let used: Vec<String> = app
                .snap
                .plugins
                .iter()
                .filter(|p| p.marketplace == m.name)
                .map(|p| p.name.clone())
                .collect();
            if !used.is_empty() {
                body.push(Line::styled(
                    format!(
                        "⚠ 이 마켓에서 설치한 플러그인 {}개: {} — 함께 어떻게 될지는 claude 가 정해요.",
                        used.len(),
                        used.join(", ")
                    ),
                    warn(),
                ));
            }
            app.confirm(
                "마켓플레이스 제거",
                body,
                "제거",
                Pending::Run {
                    label: format!("마켓 제거 {}", m.name),
                    argv,
                },
            );
        }
        _ => return None,
    }
    Some(Action::None)
}

fn add_form_key(app: &mut App, key: KeyEvent) {
    let Some(form) = app.plugins.adding.as_mut() else {
        return;
    };
    match key.code {
        KeyCode::Esc => app.plugins.adding = None,
        KeyCode::Tab | KeyCode::BackTab => form.scope = (form.scope + 1) % SCOPES.len(),
        KeyCode::Backspace => {
            form.source.pop();
            form.error = None;
        }
        KeyCode::Char(c) => {
            form.source.push(c);
            form.error = None;
        }
        KeyCode::Enter => match marketplace::check_source(&form.source) {
            Err(why) => form.error = Some(why),
            Ok(()) => {
                let source = form.source.trim().to_string();
                let scope = SCOPES[form.scope];
                app.plugins.adding = None;
                let argv = marketplace::market_add_argv(&source, scope);
                let mut body = command_lines(&argv);
                body.push(Line::raw(format!(
                    "범위: {}",
                    marketplace::scope_label(scope)
                )));
                if scope != "user" {
                    body.push(Line::raw(format!("폴더: {}", app.cwd.display())));
                }
                body.push(Line::styled(
                    "마켓플레이스는 플러그인 목록일 뿐이에요. 설치는 찾아보기에서 따로 해요.",
                    ratatui::style::Style::new().fg(crate::ui::theme::MUTED),
                ));
                app.confirm(
                    "마켓플레이스 추가",
                    body,
                    "추가",
                    Pending::Run {
                        label: format!("마켓 추가 {source}"),
                        argv,
                    },
                );
            }
        },
        _ => {}
    }
}

// ── 찾아보기 ──────────────────────────────────────────────

fn browse_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    if key.code == KeyCode::Char('r') {
        app.reload();
        load_catalog(app);
        app.status = Some("마켓플레이스 목록을 다시 읽었어요".into());
        return Some(Action::None);
    }
    let n = app.plugins.visible().len();
    let st = &mut app.plugins;
    let move_to =
        |st: &mut State, i: isize| st.sel = i.clamp(0, n.saturating_sub(1) as isize) as usize;
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => move_to(st, st.sel as isize + 1),
        KeyCode::Up | KeyCode::Char('k') => move_to(st, st.sel as isize - 1),
        KeyCode::PageDown => move_to(st, st.sel as isize + 10),
        KeyCode::PageUp => move_to(st, st.sel as isize - 10),
        KeyCode::Home | KeyCode::Char('g') => move_to(st, 0),
        KeyCode::End | KeyCode::Char('G') => move_to(st, n as isize),
        KeyCode::Char('/') => st.typing = true,
        KeyCode::Esc if !st.filter.is_empty() => {
            st.filter.clear();
            st.sel = 0;
        }
        KeyCode::Esc => st.view = View::Installed,
        KeyCode::Enter => {
            if st.selected().is_some() {
                st.scope_pick = Some(0);
            }
        }
        _ => return None,
    }
    Some(Action::None)
}

fn filter_key(app: &mut App, key: KeyEvent) {
    let st = &mut app.plugins;
    match key.code {
        KeyCode::Enter => st.typing = false,
        KeyCode::Esc => {
            st.typing = false;
            st.filter.clear();
        }
        KeyCode::Backspace => {
            st.filter.pop();
        }
        KeyCode::Char(c) => st.filter.push(c),
        _ => {}
    }
    st.sel = 0;
}

fn scope_key(app: &mut App, key: KeyEvent) {
    let Some(i) = app.plugins.scope_pick else {
        return;
    };
    let chosen = match key.code {
        KeyCode::Down | KeyCode::Char('j') => {
            app.plugins.scope_pick = Some((i + 1).min(SCOPES.len() - 1));
            None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.plugins.scope_pick = Some(i.saturating_sub(1));
            None
        }
        KeyCode::Char('u') => Some(0),
        KeyCode::Char('p') => Some(1),
        KeyCode::Char('l') => Some(2),
        KeyCode::Enter => Some(i),
        KeyCode::Esc | KeyCode::Char('q') => {
            app.plugins.scope_pick = None;
            None
        }
        _ => None,
    };
    if let Some(scope) = chosen {
        app.plugins.scope_pick = None;
        ask_install(app, SCOPES[scope]);
    }
}

fn ask_install(app: &mut App, scope: &str) {
    let Some(p) = app.plugins.selected().cloned() else {
        return;
    };
    let argv = marketplace::install_argv(&p.name, &p.market, scope);
    let mut body = command_lines(&argv);
    body.push(Line::raw(format!(
        "범위: {}",
        marketplace::scope_label(scope)
    )));
    if scope != "user" {
        body.push(Line::raw(format!("폴더: {}", app.cwd.display())));
    }
    body.push(Line::raw(format!("출처: {}", p.source_text)));
    if is_installed(app, &p.id()) {
        body.push(Line::styled(
            "이미 설치된 플러그인이에요 (다른 범위일 수 있어요).",
            warn(),
        ));
    }
    body.push(Line::default());
    body.extend(component_lines(&p));
    body.push(restart_note());
    app.confirm(
        "플러그인 설치",
        body,
        "설치",
        Pending::Run {
            label: format!("설치 {}", p.name),
            argv,
        },
    );
}

/// 설치 확인 창에 넣을 훅 · MCP 안내.
pub fn component_lines(p: &MarketPlugin) -> Vec<Line<'static>> {
    let c = &p.components;
    let mut out = Vec::new();
    match c.hooks {
        Some(true) => out.push(Line::styled(
            "⚠ 훅이 있어요: Claude Code 이벤트마다 이 플러그인의 명령이 실행돼요.",
            warn(),
        )),
        Some(false) => out.push(Line::raw("훅: 없음")),
        None => out.push(Line::raw(
            "훅: 알 수 없음 (원격 소스라 설치 전에는 확인할 수 없어요)",
        )),
    }
    match &c.mcp {
        Some(list) if !list.is_empty() => out.push(Line::styled(
            format!("⚠ MCP 서버가 있어요: {}", list.join(", ")),
            warn(),
        )),
        Some(_) => out.push(Line::raw("MCP: 없음")),
        None => out.push(Line::raw("MCP: 알 수 없음")),
    }
    if c.lsp {
        out.push(Line::raw("LSP 서버를 함께 띄워요."));
    }
    out
}

/// 여러 명령을 한 줄씩 보여 주고 빈 줄 하나.
fn steps_lines(steps: &[Vec<String>]) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = steps
        .iter()
        .map(|argv| {
            Line::from(vec![
                Span::styled("$ ", ratatui::style::Style::new().fg(crate::ui::theme::DIM)),
                Span::styled(
                    argv.join(" "),
                    ratatui::style::Style::new().fg(crate::ui::theme::GREEN),
                ),
            ])
        })
        .collect();
    lines.push(Line::default());
    lines
}

fn command_lines(argv: &[String]) -> Vec<Line<'static>> {
    vec![
        Line::from(vec![
            Span::styled("$ ", ratatui::style::Style::new().fg(crate::ui::theme::DIM)),
            Span::styled(
                argv.join(" "),
                ratatui::style::Style::new().fg(crate::ui::theme::GREEN),
            ),
        ]),
        Line::default(),
    ]
}

fn warn() -> ratatui::style::Style {
    ratatui::style::Style::new().fg(crate::ui::theme::YELLOW)
}

fn restart_note() -> Line<'static> {
    Line::styled(
        "실행 중인 Claude Code 세션에는 다시 시작해야 반영돼요.",
        ratatui::style::Style::new().fg(crate::ui::theme::MUTED),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marketplace::Components;

    fn mp(name: &str, market: &str, desc: &str) -> MarketPlugin {
        MarketPlugin {
            name: name.into(),
            market: market.into(),
            description: desc.into(),
            category: "dev".into(),
            version: None,
            local_dir: None,
            source_text: String::new(),
            components: Components::default(),
        }
    }

    #[test]
    fn filter_matches_name_market_and_description() {
        let mut st = State::default();
        st.catalog.plugins = vec![mp("alpha", "m1", "Postgres 도구"), mp("beta", "team", "x")];
        assert_eq!(st.visible().len(), 2);
        st.filter = "POSTGRES".into();
        assert_eq!(st.visible()[0].name, "alpha");
        st.filter = "team".into();
        assert_eq!(st.visible()[0].name, "beta");
        st.filter = "zzz".into();
        assert!(st.selected().is_none());
    }

    #[test]
    fn component_lines_mention_hooks_and_mcp() {
        let mut p = mp("a", "m", "");
        p.components = Components {
            hooks: Some(true),
            mcp: Some(vec!["db".into()]),
            lsp: false,
        };
        let text: String = component_lines(&p).iter().map(|l| l.to_string()).collect();
        assert!(text.contains("훅이 있어요") && text.contains("db"));
        p.components = Components::default();
        let text: String = component_lines(&p).iter().map(|l| l.to_string()).collect();
        assert!(text.contains("알 수 없음"));
    }
}
