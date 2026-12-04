//! claudemgr 가 화면에 보여 주는 데이터. scan.rs 가 채우고 ui 가 읽기만 한다.

use std::path::PathBuf;

use serde_json::Value;

/// 값이 어디서 왔는지. 화면에서는 [G] [P] [L] [M] [⊕ 이름] 배지로 보인다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// 관리 정책 (/Library/Application Support/ClaudeCode)
    Managed,
    /// 사용자 전역 (~/.claude, ~/.claude.json)
    Global,
    /// 현재 폴더보다 위에 있는 폴더
    Parent,
    /// 현재 폴더(프로젝트)
    Project,
    /// 프로젝트 안이지만 git 에 넣지 않는 개인 파일
    Local,
    /// 플러그인이 가져온 것
    Plugin(String),
}

impl Source {
    pub fn badge(&self) -> String {
        match self {
            Source::Managed => "[M]".into(),
            Source::Global => "[G]".into(),
            Source::Parent | Source::Project => "[P]".into(),
            Source::Local => "[L]".into(),
            Source::Plugin(name) => format!("[⊕ {name}]"),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Source::Managed => "관리 정책".into(),
            Source::Global => "사용자 전역".into(),
            Source::Parent => "상위 폴더".into(),
            Source::Project => "이 프로젝트".into(),
            Source::Local => "로컬 (git 제외)".into(),
            Source::Plugin(name) => format!("플러그인 {name}"),
        }
    }

    pub fn is_plugin(&self) -> bool {
        matches!(self, Source::Plugin(_))
    }
}

/// CLAUDE.md 로드 체인의 한 칸. 없는 파일도 "만들 수 있는 자리"로 담는다.
#[derive(Clone, Debug)]
pub struct MemoryFile {
    pub source: Source,
    pub path: PathBuf,
    pub exists: bool,
    pub content: String,
}

impl MemoryFile {
    pub fn line_count(&self) -> usize {
        self.content.lines().count()
    }

    /// 대략적인 토큰 수. 정확한 값이 아니라 크기 감을 주는 용도.
    pub fn approx_tokens(&self) -> usize {
        approx_tokens(&self.content)
    }
}

pub fn approx_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

#[derive(Clone, Debug)]
pub struct SettingsFile {
    pub source: Source,
    pub path: PathBuf,
    pub exists: bool,
    pub keys: usize,
}

/// 여러 settings 파일을 합친 최상위 키 하나 (규칙: merge.rs).
#[derive(Clone, Debug)]
pub struct Setting {
    pub key: String,
    /// 합친 결과 (모든 범위의 값이 무시되면 Null)
    pub value: Value,
    /// 최종 값을 정한 범위 (보안 예외가 적용되면 그 범위)
    pub source: Source,
    /// 이 키를 정의한 범위별 원래 값, 낮은 우선순위부터
    pub layers: Vec<(Source, Value)>,
    /// 적용된 보안 예외 · 무시된 값 설명 (exceptions.rs)
    pub notes: Vec<String>,
}

impl Setting {
    /// 이 키를 정의한 범위들
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.layers.iter().map(|(s, _)| s)
    }
}

#[derive(Clone, Debug)]
pub struct Hook {
    pub event: String,
    pub matcher: Option<String>,
    pub command: String,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub marketplace: String,
    pub version: String,
    pub enabled: bool,
    pub path: PathBuf,
    pub description: Option<String>,
    pub skills: usize,
    pub commands: usize,
    pub agents: usize,
    pub has_hooks: bool,
    pub mcp: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Skill,
    Command,
    Agent,
}

impl ItemKind {
    pub fn tag(self) -> &'static str {
        match self {
            ItemKind::Skill => "skill",
            ItemKind::Command => "cmd",
            ItemKind::Agent => "agent",
        }
    }
}

/// 스킬 · 명령 · 에이전트 하나.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub kind: ItemKind,
    pub source: Source,
    pub path: PathBuf,
    pub description: Option<String>,
    /// claude.ai 에서 동기화된 스킬 (~/.claude/skills/synced)
    pub synced: bool,
}

#[derive(Clone, Debug)]
pub struct McpServer {
    pub name: String,
    pub source: Source,
    pub kind: String,
    pub detail: String,
    /// env · headers 값은 가린 설정
    pub config: Value,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub cwd: PathBuf,
    pub home: PathBuf,
    pub memory: Vec<MemoryFile>,
    pub settings_files: Vec<SettingsFile>,
    pub settings: Vec<Setting>,
    pub hooks: Vec<Hook>,
    pub plugins: Vec<Plugin>,
    pub items: Vec<Item>,
    pub mcp: Vec<McpServer>,
    pub warnings: Vec<String>,
}

impl Snapshot {
    pub fn items_of(&self, source: &Source, kind: ItemKind) -> usize {
        self.items
            .iter()
            .filter(|i| &i.source == source && i.kind == kind)
            .count()
    }
}
