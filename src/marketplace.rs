//! 알려진 마켓플레이스의 플러그인 목록과 `claude plugin …` 명령 만들기.
//!
//! 읽는 파일 (읽기만 한다):
//! - `~/.claude/plugins/known_marketplaces.json` : `{ 이름: { installLocation, source, … } }`
//! - `<installLocation>/.claude-plugin/marketplace.json` : `{ name, plugins: [{ name, description, category, source, … }] }`
//! - `~/.claude/plugins/installed_plugins.json` : `{ plugins: { "이름@마켓": [{ scope, projectPath?, … }] } }`
//!
//! 플러그인을 바꾸는 일은 파일을 직접 건드리지 않고 `claude plugin` CLI 에 맡긴다.
//! 옵션은 `claude plugin <cmd> --help` 로 확인한 것만 쓴다.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub const SCOPES: [&str; 3] = ["user", "project", "local"];

pub fn scope_label(scope: &str) -> &'static str {
    match scope {
        "user" => "사용자 전역 (~/.claude)",
        "project" => "이 프로젝트 (.claude/settings.json, git 공유)",
        "local" => "로컬 (.claude/settings.local.json, git 제외)",
        "managed" => "관리 정책",
        _ => "알 수 없는 범위",
    }
}

/// 설치하기 전에 알 수 있는 구성 요소. `None` 은 "알 수 없음".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Components {
    pub hooks: Option<bool>,
    pub mcp: Option<Vec<String>>,
    pub lsp: bool,
}

#[derive(Clone, Debug)]
pub struct MarketPlugin {
    pub name: String,
    pub market: String,
    pub description: String,
    pub category: String,
    pub version: Option<String>,
    /// 마켓 폴더 안에 있는 플러그인이면 그 폴더, 원격(git · url)이면 None
    pub local_dir: Option<PathBuf>,
    pub source_text: String,
    pub components: Components,
}

impl MarketPlugin {
    pub fn id(&self) -> String {
        format!("{}@{}", self.name, self.market)
    }
}

#[derive(Default)]
pub struct Catalog {
    pub plugins: Vec<MarketPlugin>,
    pub warnings: Vec<String>,
}

/// 설치 기록 하나: 어느 범위에, 어느 프로젝트에.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    pub scope: String,
    pub project: Option<PathBuf>,
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn load_catalog(claude: &Path) -> Catalog {
    let mut cat = Catalog::default();
    let known_path = claude.join("plugins/known_marketplaces.json");
    let Some(known) = read_json(&known_path) else {
        cat.warnings
            .push(format!("{} 를 읽지 못했어요", known_path.display()));
        return cat;
    };
    let Some(map) = known.as_object() else {
        return cat;
    };
    for (market, info) in map {
        let dir = info
            .get("installLocation")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| claude.join("plugins/marketplaces").join(market));
        let manifest = dir.join(".claude-plugin/marketplace.json");
        match read_json(&manifest) {
            Some(v) => cat.plugins.extend(parse_marketplace(market, &dir, &v)),
            None => cat
                .warnings
                .push(format!("{market}: marketplace.json 을 읽지 못했어요")),
        }
    }
    cat.plugins
        .sort_by(|a, b| a.market.cmp(&b.market).then_with(|| a.name.cmp(&b.name)));
    cat
}

pub fn parse_marketplace(market: &str, dir: &Path, v: &Value) -> Vec<MarketPlugin> {
    let mut out = Vec::new();
    for p in v
        .get("plugins")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(name) = p.get("name").and_then(Value::as_str) else {
            continue;
        };
        let s = |k: &str| p.get(k).and_then(Value::as_str).map(String::from);
        let source = p.get("source");
        let (local_dir, source_text) = match source {
            Some(Value::String(rel)) => {
                let rel = rel.trim_start_matches("./");
                (Some(dir.join(rel)), format!("./{rel}"))
            }
            Some(Value::Object(o)) => {
                let kind = o.get("source").and_then(Value::as_str).unwrap_or("?");
                let at = ["repo", "url", "package"]
                    .iter()
                    .find_map(|k| o.get(*k).and_then(Value::as_str))
                    .unwrap_or("");
                let path = o
                    .get("path")
                    .and_then(Value::as_str)
                    .map(|p| format!(" · {p}"))
                    .unwrap_or_default();
                (None, format!("{kind} {at}{path}"))
            }
            _ => (None, "?".into()),
        };
        let components = components(p, local_dir.as_deref());
        out.push(MarketPlugin {
            name: name.to_string(),
            market: market.to_string(),
            description: s("description").unwrap_or_default(),
            category: s("category").unwrap_or_default(),
            version: s("version"),
            local_dir,
            source_text,
            components,
        });
    }
    out
}

/// 마켓 항목과 (마켓 안에 있으면) 플러그인 폴더를 보고 훅 · MCP 유무를 짐작한다.
fn components(entry: &Value, dir: Option<&Path>) -> Components {
    let manifest = dir.and_then(|d| read_json(&d.join(".claude-plugin/plugin.json")));
    let field = |k: &str| {
        entry
            .get(k)
            .or_else(|| manifest.as_ref().and_then(|m| m.get(k)))
    };
    let lsp = field("lspServers").is_some();

    let hooks =
        if field("hooks").is_some() || dir.is_some_and(|d| d.join("hooks/hooks.json").is_file()) {
            Some(true)
        } else if dir.is_some_and(Path::is_dir) {
            Some(false)
        } else {
            None
        };

    let mut mcp: Option<Vec<String>> = None;
    let mut add = |v: &Value| {
        let list = mcp.get_or_insert_with(Vec::new);
        match v.get("mcpServers").unwrap_or(v) {
            Value::Object(o) => list.extend(o.keys().cloned()),
            Value::String(s) => list.push(s.clone()),
            _ => {}
        }
    };
    if let Some(v) = field("mcpServers") {
        add(v);
    }
    if let Some(v) = dir.and_then(|d| read_json(&d.join(".mcp.json"))) {
        add(&v);
    }
    if mcp.is_none() && dir.is_some_and(Path::is_dir) {
        mcp = Some(Vec::new());
    }
    Components { hooks, mcp, lsp }
}

/// 설치 기록: id → 설치된 범위들.
pub fn installs(claude: &Path) -> Vec<(String, Install)> {
    let Some(v) = read_json(&claude.join("plugins/installed_plugins.json")) else {
        return Vec::new();
    };
    parse_installs(&v)
}

pub fn parse_installs(v: &Value) -> Vec<(String, Install)> {
    let mut out = Vec::new();
    for (id, entries) in v
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for e in entries.as_array().into_iter().flatten() {
            out.push((
                id.clone(),
                Install {
                    scope: e
                        .get("scope")
                        .and_then(Value::as_str)
                        .unwrap_or("user")
                        .to_string(),
                    project: e
                        .get("projectPath")
                        .and_then(Value::as_str)
                        .map(PathBuf::from),
                },
            ));
        }
    }
    out
}

/// 이 폴더에서 보이는 설치 기록 하나를 고른다: 사용자 전역이거나 이 프로젝트의 것.
pub fn install_for<'a>(all: &'a [(String, Install)], id: &str, cwd: &Path) -> Option<&'a Install> {
    let mine = |i: &&Install| i.project.as_deref().is_none_or(|p| p == cwd);
    let list: Vec<&Install> = all
        .iter()
        .filter(|(k, _)| k == id)
        .map(|(_, i)| i)
        .collect();
    list.iter()
        .copied()
        .find(|i| mine(i) && i.scope != "user")
        .or_else(|| list.iter().copied().find(mine))
}

// ── 새 버전 ───────────────────────────────────────────────

/// 받아 둔 마켓플레이스 사본 기준으로, 플러그인 id → 마켓에 있는 버전.
/// 마켓 안에 있는 플러그인은 `plugin.json` 의 version 을 먼저 보고, 없으면 마켓 항목의 version.
/// 원격(git · url) 플러그인은 마켓 항목에 version 이 있을 때만 알 수 있다.
pub fn latest_versions(catalog: &Catalog) -> HashMap<String, String> {
    catalog
        .plugins
        .iter()
        .filter_map(|p| {
            let from_manifest = p.local_dir.as_ref().and_then(|d| {
                read_json(&d.join(".claude-plugin/plugin.json"))?
                    .get("version")?
                    .as_str()
                    .map(String::from)
            });
            Some((p.id(), from_manifest.or_else(|| p.version.clone())?))
        })
        .collect()
}

/// `available` 이 `installed` 보다 새 버전인지. 숫자 점 형식(1.2.3, v1.2)이면 크기로,
/// 아니면 문자열이 다르면 새 버전으로 본다. 설치 버전을 모르면(빈 값 · "unknown") 판단하지 않는다.
pub fn is_newer(installed: &str, available: &str) -> bool {
    let installed = installed.trim();
    let available = available.trim();
    if installed.is_empty() || installed == "unknown" || available.is_empty() {
        return false;
    }
    match (version_parts(installed), version_parts(available)) {
        (Some(a), Some(b)) => {
            let n = a.len().max(b.len());
            let pad = |v: &[u64]| {
                (0..n)
                    .map(|i| v.get(i).copied().unwrap_or(0))
                    .collect::<Vec<_>>()
            };
            pad(&b) > pad(&a)
        }
        _ => installed != available,
    }
}

fn version_parts(v: &str) -> Option<Vec<u64>> {
    let core = v.trim_start_matches('v').split(['-', '+']).next()?;
    core.split('.').map(|x| x.parse().ok()).collect()
}

// ── 명령 ──────────────────────────────────────────────────

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// `claude plugin enable|disable <id>` — 범위는 CLI 의 auto-detect 에 맡긴다.
pub fn toggle_argv(id: &str, enable: bool) -> Vec<String> {
    argv(&[
        "claude",
        "plugin",
        if enable { "enable" } else { "disable" },
        id,
    ])
}

/// `claude plugin update <id> [--scope s]`
pub fn update_argv(id: &str, scope: Option<&str>) -> Vec<String> {
    let mut v = argv(&["claude", "plugin", "update", id]);
    if let Some(s) = scope {
        v.extend(argv(&["--scope", s]));
    }
    v
}

/// `claude plugin uninstall <id> --scope s` — 기본값이 user 라서 범위를 꼭 적는다.
pub fn uninstall_argv(id: &str, scope: &str) -> Vec<String> {
    argv(&["claude", "plugin", "uninstall", id, "--scope", scope])
}

/// `claude plugin install <name>@<market> --scope s`
pub fn install_argv(name: &str, market: &str, scope: &str) -> Vec<String> {
    let id = format!("{name}@{market}");
    argv(&["claude", "plugin", "install", &id, "--scope", scope])
}

// ── 마켓플레이스 ──────────────────────────────────────────

/// 등록된 마켓플레이스 하나 (`known_marketplaces.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Market {
    pub name: String,
    /// "github owner/repo", "url https://…", "path /…"
    pub source_text: String,
    pub location: PathBuf,
    /// ISO 시각 문자열 그대로 (없으면 빈 값)
    pub last_updated: String,
    /// marketplace.json 의 플러그인 수 (못 읽으면 None)
    pub plugins: Option<usize>,
}

pub fn describe_source(src: &Value) -> String {
    let kind = src.get("source").and_then(Value::as_str).unwrap_or("?");
    let detail = ["repo", "url", "path"]
        .iter()
        .find_map(|k| src.get(*k).and_then(Value::as_str))
        .unwrap_or("");
    format!("{kind} {detail}").trim().to_string()
}

pub fn load_markets(claude: &Path) -> Vec<Market> {
    let Some(known) = read_json(&claude.join("plugins/known_marketplaces.json")) else {
        return Vec::new();
    };
    parse_markets(&known, claude)
}

pub fn parse_markets(known: &Value, claude: &Path) -> Vec<Market> {
    let mut out: Vec<Market> = known
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, info)| {
            let location = info
                .get("installLocation")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| claude.join("plugins/marketplaces").join(name));
            let plugins = read_json(&location.join(".claude-plugin/marketplace.json")).map(|v| {
                v.get("plugins")
                    .and_then(Value::as_array)
                    .map_or(0, |a| a.len())
            });
            Market {
                name: name.clone(),
                source_text: info.get("source").map(describe_source).unwrap_or_default(),
                last_updated: info
                    .get("lastUpdated")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                location,
                plugins,
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// `claude plugin marketplace add <source> --scope s`
pub fn market_add_argv(source: &str, scope: &str) -> Vec<String> {
    argv(&[
        "claude",
        "plugin",
        "marketplace",
        "add",
        source,
        "--scope",
        scope,
    ])
}

/// `claude plugin marketplace update [name]` — 이름이 없으면 모두.
pub fn market_update_argv(name: Option<&str>) -> Vec<String> {
    let mut v = argv(&["claude", "plugin", "marketplace", "update"]);
    if let Some(n) = name {
        v.push(n.to_string());
    }
    v
}

/// `claude plugin marketplace remove <name>` — 범위를 빼면 모든 범위의 선언에서 지운다.
pub fn market_remove_argv(name: &str) -> Vec<String> {
    argv(&["claude", "plugin", "marketplace", "remove", name])
}

/// 추가할 출처 입력이 그럴듯한지. 실제 확인은 CLI 가 한다.
pub fn check_source(source: &str) -> Result<(), &'static str> {
    let s = source.trim();
    if s.is_empty() {
        return Err("출처를 입력하세요 (owner/repo, URL, 경로)");
    }
    if s.contains(char::is_whitespace) {
        return Err("공백이 들어 있어요");
    }
    let looks_ok = s.starts_with("https://")
        || s.starts_with("git@")
        || s.starts_with('/')
        || s.starts_with("./")
        || s.starts_with("../")
        || s.starts_with('~')
        || s.split('/').filter(|p| !p.is_empty()).count() == 2;
    if looks_ok {
        Ok(())
    } else {
        Err("owner/repo, https://…, git@…, 경로 중 하나로 적어 주세요")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn argv_shapes() {
        assert_eq!(
            toggle_argv("a@m", true),
            ["claude", "plugin", "enable", "a@m"]
        );
        assert_eq!(
            toggle_argv("a@m", false),
            ["claude", "plugin", "disable", "a@m"]
        );
        assert_eq!(
            update_argv("a@m", None),
            ["claude", "plugin", "update", "a@m"]
        );
        assert_eq!(
            update_argv("a@m", Some("project")),
            ["claude", "plugin", "update", "a@m", "--scope", "project"]
        );
        assert_eq!(
            uninstall_argv("a@m", "user"),
            ["claude", "plugin", "uninstall", "a@m", "--scope", "user"]
        );
        assert_eq!(
            install_argv("a", "m", "local"),
            ["claude", "plugin", "install", "a@m", "--scope", "local"]
        );
    }

    #[test]
    fn parses_marketplace_sources_and_components() {
        let tmp = std::env::temp_dir().join(format!("claudemgr-mkt-{}", std::process::id()));
        let local = tmp.join("plugins/withhooks");
        fs::create_dir_all(local.join("hooks")).unwrap();
        fs::write(local.join("hooks/hooks.json"), "{}").unwrap();
        fs::write(local.join(".mcp.json"), r#"{"mcpServers":{"db":{}}}"#).unwrap();
        let plain = tmp.join("plugins/plain");
        fs::create_dir_all(&plain).unwrap();

        let v = json!({"plugins": [
            {"name": "withhooks", "description": "d", "category": "dev", "source": "./plugins/withhooks"},
            {"name": "plain", "source": "./plugins/plain"},
            {"name": "remote", "source": {"source": "github", "repo": "o/r"}},
            {"name": "lsp", "source": {"source": "url", "url": "https://x"}, "lspServers": {}},
            {"description": "이름 없음"}
        ]});
        let list = parse_marketplace("m", &tmp, &v);
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].id(), "withhooks@m");
        assert_eq!(list[0].components.hooks, Some(true));
        assert_eq!(list[0].components.mcp, Some(vec!["db".to_string()]));
        assert_eq!(
            list[1].components,
            Components {
                hooks: Some(false),
                mcp: Some(vec![]),
                lsp: false
            }
        );
        assert_eq!(list[2].components, Components::default());
        assert_eq!(list[2].source_text, "github o/r");
        assert!(list[3].components.lsp);
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn picks_install_for_this_folder() {
        let v = json!({"plugins": {
            "a@m": [{"scope": "user"}, {"scope": "project", "projectPath": "/p"}],
            "b@m": [{"scope": "local", "projectPath": "/other"}]
        }});
        let all = parse_installs(&v);
        assert_eq!(
            install_for(&all, "a@m", Path::new("/p")).unwrap().scope,
            "project"
        );
        assert_eq!(
            install_for(&all, "a@m", Path::new("/q")).unwrap().scope,
            "user"
        );
        assert!(install_for(&all, "b@m", Path::new("/p")).is_none());
        assert!(install_for(&all, "c@m", Path::new("/p")).is_none());
    }

    #[test]
    fn markets_and_market_commands() {
        let known = json!({
            "b-team": {"source": {"source": "github", "repo": "o/team"}, "installLocation": "/nope/b", "lastUpdated": "2026-11-21T01:39:31Z"},
            "a-local": {"source": {"source": "directory", "path": "/x/m"}}
        });
        let list = parse_markets(&known, Path::new("/home/.claude"));
        assert_eq!(list[0].name, "a-local");
        assert_eq!(list[0].source_text, "directory /x/m");
        assert_eq!(
            list[0].location,
            PathBuf::from("/home/.claude/plugins/marketplaces/a-local")
        );
        assert_eq!(list[1].source_text, "github o/team");
        assert_eq!(list[1].plugins, None);
        assert_eq!(
            market_add_argv("o/r", "project").join(" "),
            "claude plugin marketplace add o/r --scope project"
        );
        assert_eq!(
            market_update_argv(None).join(" "),
            "claude plugin marketplace update"
        );
        assert_eq!(
            market_update_argv(Some("m")).join(" "),
            "claude plugin marketplace update m"
        );
        assert_eq!(
            market_remove_argv("m").join(" "),
            "claude plugin marketplace remove m"
        );
    }

    #[test]
    fn source_check() {
        for ok in [
            "owner/repo",
            "https://example.com/m.json",
            "git@github.com:o/r.git",
            "./plugins",
            "~/m",
            "/abs",
        ] {
            assert!(check_source(ok).is_ok(), "{ok}");
        }
        for bad in ["", "  ", "just-a-name", "a b/c"] {
            assert!(check_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn newer_versions() {
        assert!(is_newer("0.2.3", "0.2.4"));
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(is_newer("1.0", "1.0.1"));
        assert!(is_newer("v1.2.0", "1.3.0"));
        assert!(!is_newer("0.2.4", "0.2.3"));
        assert!(!is_newer("1.0.0", "1.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("", "1.0.0"));
        assert!(!is_newer("unknown", "1.0.0"));
        assert!(is_newer("abc", "def"));
    }

    #[test]
    fn latest_prefers_plugin_json() {
        let dir = std::env::temp_dir().join(format!("claudemgr-latest-{}", std::process::id()));
        let plug = dir.join("plugins/a/.claude-plugin");
        fs::create_dir_all(&plug).unwrap();
        fs::write(
            plug.join("plugin.json"),
            r#"{"name":"a","version":"0.3.0"}"#,
        )
        .unwrap();
        let v: Value = serde_json::from_str(
            r#"{"plugins":[
                {"name":"a","source":"./plugins/a","version":"0.1.0"},
                {"name":"b","source":{"source":"github","repo":"o/b"},"version":"2.0.0"},
                {"name":"c","source":{"source":"github","repo":"o/c"}}
            ]}"#,
        )
        .unwrap();
        let cat = Catalog {
            plugins: parse_marketplace("m", &dir, &v),
            warnings: Vec::new(),
        };
        let latest = latest_versions(&cat);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(latest.get("a@m").map(String::as_str), Some("0.3.0"));
        assert_eq!(latest.get("b@m").map(String::as_str), Some("2.0.0"));
        assert!(!latest.contains_key("c@m"));
    }
}
