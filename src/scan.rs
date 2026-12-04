//! 디스크에서 Claude Code 설정을 읽어 Snapshot 을 만든다. 읽기만 하고 아무것도 쓰지 않는다.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::exceptions;
use crate::model::*;

pub const MANAGED_DIR: &str = "/Library/Application Support/ClaudeCode";

pub fn scan(cwd: &Path) -> Snapshot {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let claude = home.join(".claude");

    let memory = scan_memory(&claude, cwd);
    let (settings_files, settings, raw) = scan_settings(&claude, cwd);
    let enabled = enabled_plugins(&settings);
    let plugins = scan_plugins(&claude, &enabled);

    let mut hooks = Vec::new();
    for (source, value) in &raw {
        collect_hooks(value, source, &mut hooks);
    }
    for p in plugins.iter().filter(|p| p.enabled) {
        if let Some(v) = read_json(&p.path.join("hooks/hooks.json")) {
            collect_hooks(&v, &Source::Plugin(p.name.clone()), &mut hooks);
        }
    }

    let items = scan_items(&claude, cwd, &plugins);
    let mcp = scan_mcp(&home, cwd, &plugins);

    let mut snap = Snapshot {
        cwd: cwd.to_path_buf(),
        home,
        memory,
        settings_files,
        settings,
        hooks,
        plugins,
        items,
        mcp,
        warnings: Vec::new(),
    };
    snap.warnings = warnings(&snap);
    snap
}

pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn read_dir_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            // .bucket-… 같은 숨김 항목은 건너뛴다
            !p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'))
        })
        .collect();
    out.sort();
    out
}

// ── CLAUDE.md ─────────────────────────────────────────────

fn memory_file(source: Source, path: PathBuf) -> MemoryFile {
    let content = fs::read_to_string(&path).ok();
    MemoryFile {
        source,
        exists: content.is_some(),
        content: content.unwrap_or_default(),
        path,
    }
}

/// Claude Code 가 읽는 순서대로: 관리 정책 → 전역 → 루트부터 현재 폴더까지.
/// 현재 폴더의 자리는 파일이 없어도 보여 준다 (만들 수 있는 위치).
fn scan_memory(claude: &Path, cwd: &Path) -> Vec<MemoryFile> {
    let mut out = Vec::new();

    let managed = memory_file(Source::Managed, Path::new(MANAGED_DIR).join("CLAUDE.md"));
    if managed.exists {
        out.push(managed);
    }
    let global_path = claude.join("CLAUDE.md");
    out.push(memory_file(Source::Global, global_path.clone()));

    let dirs: Vec<&Path> = cwd.ancestors().collect();
    for dir in dirs.into_iter().rev() {
        let here = dir == cwd;
        let shared = if here {
            Source::Project
        } else {
            Source::Parent
        };
        let candidates = [
            (shared.clone(), dir.join("CLAUDE.md")),
            (shared, dir.join(".claude/CLAUDE.md")),
            (Source::Local, dir.join("CLAUDE.local.md")),
        ];
        for (source, path) in candidates {
            if path == global_path {
                continue;
            }
            let f = memory_file(source, path);
            if f.exists || here {
                out.push(f);
            }
        }
    }
    out
}

// ── settings.json ─────────────────────────────────────────

type RawSettings = Vec<(Source, Value)>;

/// 우선순위가 낮은 것부터 읽어 Claude Code 규칙대로 합친다 (merge.rs, 예외는 exceptions.rs).
fn scan_settings(claude: &Path, cwd: &Path) -> (Vec<SettingsFile>, Vec<Setting>, RawSettings) {
    let files = [
        (Source::Global, claude.join("settings.json")),
        (Source::Project, cwd.join(".claude/settings.json")),
        (Source::Local, cwd.join(".claude/settings.local.json")),
        (
            Source::Managed,
            Path::new(MANAGED_DIR).join("managed-settings.json"),
        ),
    ];

    let mut list = Vec::new();
    let mut layered: Vec<(String, Vec<(Source, Value)>)> = Vec::new();
    let mut raw = Vec::new();

    for (source, path) in files {
        let value = read_json(&path);
        let keys = value
            .as_ref()
            .and_then(Value::as_object)
            .map_or(0, |o| o.len());
        list.push(SettingsFile {
            source: source.clone(),
            exists: path.is_file(),
            path,
            keys,
        });

        if let Some(Value::Object(obj)) = &value {
            for (key, val) in obj {
                match layered.iter_mut().find(|(k, _)| k == key) {
                    Some((_, layers)) => layers.push((source.clone(), val.clone())),
                    None => layered.push((key.clone(), vec![(source.clone(), val.clone())])),
                }
            }
        }
        if let Some(v) = value {
            raw.push((source, v));
        }
    }
    let merged = layered
        .into_iter()
        .map(|(key, layers)| {
            let r = exceptions::resolve(&key, &layers);
            let highest = layers
                .last()
                .map(|(s, _)| s.clone())
                .unwrap_or(Source::Global);
            Setting {
                source: r.decided_by.unwrap_or(highest),
                value: r.value.unwrap_or(Value::Null),
                notes: r.notes,
                key,
                layers,
            }
        })
        .collect();
    (list, merged, raw)
}

fn enabled_plugins(settings: &[Setting]) -> HashMap<String, bool> {
    settings
        .iter()
        .find(|s| s.key == "enabledPlugins")
        .and_then(|s| s.value.as_object())
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), v.as_bool().unwrap_or(false)))
                .collect()
        })
        .unwrap_or_default()
}

fn collect_hooks(value: &Value, source: &Source, out: &mut Vec<Hook>) {
    let Some(events) = value.get("hooks").and_then(Value::as_object) else {
        return;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group
                .get("matcher")
                .and_then(Value::as_str)
                .filter(|m| !m.is_empty())
                .map(String::from);
            for h in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let command = h
                    .get("command")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("({})", str_of(h, "type")));
                out.push(Hook {
                    event: event.clone(),
                    matcher: matcher.clone(),
                    command,
                    source: source.clone(),
                });
            }
        }
    }
}

// ── 플러그인 ──────────────────────────────────────────────

fn scan_plugins(claude: &Path, enabled: &HashMap<String, bool>) -> Vec<Plugin> {
    let Some(v) = read_json(&claude.join("plugins/installed_plugins.json")) else {
        return Vec::new();
    };
    let Some(map) = v.get("plugins").and_then(Value::as_object) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (id, entries) in map {
        let Some(entry) = entries.as_array().and_then(|a| a.first()) else {
            continue;
        };
        let path = PathBuf::from(str_of(entry, "installPath"));
        let (name, marketplace) = match id.split_once('@') {
            Some((n, m)) => (n.to_string(), m.to_string()),
            None => (id.clone(), String::new()),
        };
        let description = read_json(&path.join(".claude-plugin/plugin.json")).and_then(|m| {
            m.get("description")
                .and_then(Value::as_str)
                .map(String::from)
        });
        let mcp = read_json(&path.join(".mcp.json"))
            .map(|v| {
                server_map(&v)
                    .map(|o| o.keys().cloned().collect())
                    .unwrap_or_default()
            })
            .unwrap_or_default();

        out.push(Plugin {
            id: id.clone(),
            name,
            marketplace,
            version: str_of(entry, "version"),
            enabled: enabled.get(id).copied().unwrap_or(false),
            description,
            skills: find_skills(&path.join("skills")).len(),
            commands: list_md(&path.join("commands")).len(),
            agents: list_md(&path.join("agents")).len(),
            has_hooks: path.join("hooks/hooks.json").is_file(),
            mcp,
            path,
        });
    }
    out.sort_by(|a, b| b.enabled.cmp(&a.enabled).then_with(|| a.name.cmp(&b.name)));
    out
}

// ── 스킬 · 명령 · 에이전트 ────────────────────────────────

#[derive(Default)]
pub struct FrontMatter {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// 마크다운 맨 앞 `---` 블록에서 name · description 만 꺼낸다.
pub fn front_matter(text: &str) -> FrontMatter {
    let mut fm = FrontMatter::default();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return fm;
    }
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if line.starts_with([' ', '\t']) {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim();
            let v = if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
                v[1..v.len() - 1].replace("\\\"", "\"")
            } else {
                v.trim_matches('\'').to_string()
            };
            let v = Some(v).filter(|s| !s.is_empty() && s != "|" && s != ">");
            match k.trim() {
                "name" => fm.name = v,
                "description" => fm.description = v,
                _ => {}
            }
        }
    }
    fm
}

fn front_matter_file(path: &Path) -> FrontMatter {
    fs::read_to_string(path)
        .map(|t| front_matter(&t))
        .unwrap_or_default()
}

/// skills/ 아래의 SKILL.md 들 (synced/<id>/<name>/SKILL.md 처럼 깊이 3 까지).
fn find_skills(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let skill = dir.join("SKILL.md");
        if depth > 0 && skill.is_file() {
            out.push(skill);
            return;
        }
        if depth >= 3 {
            return;
        }
        for p in read_dir_sorted(dir) {
            if p.is_dir() {
                walk(&p, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

/// commands/ · agents/ 아래 *.md. 하위 폴더는 `a:b` 이름이 된다. `_` 로 시작하는 파일은 뺀다.
fn list_md(root: &Path) -> Vec<(String, PathBuf)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        for p in read_dir_sorted(dir) {
            if p.is_dir() {
                walk(root, &p, out);
                continue;
            }
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or_default();
            if !fname.ends_with(".md") || fname.starts_with('_') {
                continue;
            }
            let rel = p.strip_prefix(root).unwrap_or(&p).with_extension("");
            out.push((rel.to_string_lossy().replace('/', ":"), p));
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn scan_items(claude: &Path, cwd: &Path, plugins: &[Plugin]) -> Vec<Item> {
    let mut out = Vec::new();
    add_items(claude, Source::Global, None, &mut out);
    add_items(&cwd.join(".claude"), Source::Project, None, &mut out);
    for p in plugins.iter().filter(|p| p.enabled) {
        add_items(
            &p.path,
            Source::Plugin(p.name.clone()),
            Some(&p.name),
            &mut out,
        );
    }
    out
}

fn add_items(root: &Path, source: Source, prefix: Option<&str>, out: &mut Vec<Item>) {
    let named = |n: &str| match prefix {
        Some(p) => format!("{p}:{n}"),
        None => n.to_string(),
    };

    for path in find_skills(&root.join("skills")) {
        let dir = path
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fm = front_matter_file(&path);
        out.push(Item {
            name: named(fm.name.as_deref().unwrap_or(&dir)),
            kind: ItemKind::Skill,
            source: source.clone(),
            description: fm.description,
            synced: path.components().any(|c| c.as_os_str() == "synced"),
            path,
        });
    }
    for (n, path) in list_md(&root.join("commands")) {
        let fm = front_matter_file(&path);
        out.push(Item {
            name: format!("/{}", named(&n)),
            kind: ItemKind::Command,
            source: source.clone(),
            description: fm.description,
            synced: false,
            path,
        });
    }
    for (n, path) in list_md(&root.join("agents")) {
        let fm = front_matter_file(&path);
        out.push(Item {
            name: named(fm.name.as_deref().unwrap_or(&n)),
            kind: ItemKind::Agent,
            source: source.clone(),
            description: fm.description,
            synced: false,
            path,
        });
    }
}

// ── MCP ───────────────────────────────────────────────────

/// `{"mcpServers": {...}}` 또는 서버 맵 자체.
fn server_map(v: &Value) -> Option<&serde_json::Map<String, Value>> {
    v.get("mcpServers").unwrap_or(v).as_object()
}

fn scan_mcp(home: &Path, cwd: &Path, plugins: &[Plugin]) -> Vec<McpServer> {
    let mut out = Vec::new();
    if let Some(v) = read_json(&home.join(".claude.json")) {
        push_servers(
            v.get("mcpServers").and_then(Value::as_object),
            Source::Global,
            &mut out,
        );
        let key = cwd.to_string_lossy();
        let local = v
            .get("projects")
            .and_then(|p| p.get(key.as_ref()))
            .and_then(|p| p.get("mcpServers"))
            .and_then(Value::as_object);
        push_servers(local, Source::Local, &mut out);
    }
    if let Some(v) = read_json(&cwd.join(".mcp.json")) {
        push_servers(server_map(&v), Source::Project, &mut out);
    }
    for p in plugins.iter().filter(|p| p.enabled) {
        if let Some(v) = read_json(&p.path.join(".mcp.json")) {
            push_servers(server_map(&v), Source::Plugin(p.name.clone()), &mut out);
        }
    }
    out
}

fn push_servers(
    map: Option<&serde_json::Map<String, Value>>,
    source: Source,
    out: &mut Vec<McpServer>,
) {
    let Some(map) = map else { return };
    for (name, cfg) in map {
        let kind = cfg
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or(if cfg.get("url").is_some() {
                "http"
            } else {
                "stdio"
            })
            .to_string();
        let detail = match cfg.get("url").and_then(Value::as_str) {
            Some(url) => url.to_string(),
            None => {
                let mut parts = vec![str_of(cfg, "command")];
                parts.extend(
                    cfg.get("args")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|a| a.as_str().map(String::from)),
                );
                parts.join(" ")
            }
        };
        let mut config = cfg.clone();
        for secret in ["env", "headers"] {
            if let Some(obj) = config.get_mut(secret).and_then(Value::as_object_mut) {
                mask_values(obj);
            }
        }
        out.push(McpServer {
            name: name.clone(),
            source: source.clone(),
            kind,
            detail,
            config,
        });
    }
}

/// 비밀값이 들어 있을 수 있는 객체의 값을 가린다.
pub fn mask_values(obj: &mut serde_json::Map<String, Value>) {
    for v in obj.values_mut() {
        *v = Value::String("••••".into());
    }
}

// ── 확인할 것 ─────────────────────────────────────────────

fn warnings(s: &Snapshot) -> Vec<String> {
    let mut w = Vec::new();
    if !s
        .memory
        .iter()
        .any(|m| m.source == Source::Global && m.exists)
    {
        w.push("전역 CLAUDE.md 가 없어 모든 프로젝트 공통 규칙이 비어 있음".to_string());
    }
    let excepted = s.settings.iter().filter(|st| !st.notes.is_empty()).count();
    if excepted > 0 {
        w.push(format!(
            "settings 키 {excepted}개에 보안 예외 · 무시된 값이 있음 (Settings 탭 ⚑)"
        ));
    }
    let off = s.plugins.iter().filter(|p| !p.enabled).count();
    if off > 0 {
        w.push(format!("설치됐지만 꺼진 플러그인 {off}개"));
    }
    let mut missing = BTreeSet::new();
    for h in &s.hooks {
        if let Some(bin) = h.command.split_whitespace().next()
            && bin.starts_with('/')
            && !Path::new(bin).exists()
        {
            missing.insert(bin.to_string());
        }
    }
    for bin in missing {
        w.push(format!("훅 실행 파일이 없음: {bin}"));
    }
    let hook_plugins: BTreeSet<&str> = s
        .hooks
        .iter()
        .filter_map(|h| match &h.source {
            Source::Plugin(n) => Some(n.as_str()),
            _ => None,
        })
        .collect();
    if !hook_plugins.is_empty() {
        let names: Vec<&str> = hook_plugins.into_iter().collect();
        w.push(format!("플러그인이 훅을 추가함: {}", names.join(", ")));
    }
    w
}
