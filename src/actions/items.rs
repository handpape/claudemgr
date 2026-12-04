//! 4 · Skills · Commands · Agents 탭의 관리 기능.
//!
//! - `n` 새로 만들기 폼 → `Pending::Write` → 저장되면 바로 $EDITOR
//! - `c` 복제 (플러그인 것도 됨) → `Pending::Copy`, 스킬은 폴더째
//! - `m` 범위 이동 [G]↔[P] → `Pending::Move`, 스킬은 폴더째
//! - `x` 휴지통 → `Pending::Trash`, 스킬은 폴더째
//! - `s` 범위 필터 (전체 / 전역 / 프로젝트 / 플러그인)
//!
//! 필터가 있어서 이 탭의 `app.sel` 은 `visible()` 목록 안의 위치다. 그래서 이동 키와 `e` 도 여기서 처리한다.

use std::fs;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};

use crate::app::{Action, App, Pending};
use crate::model::{Item, ItemKind, Source};
use crate::ui::theme::*;
use crate::ui::{fg, tilde};

// ── 상태 ──────────────────────────────────────────────────

#[derive(Default)]
pub struct ItemsUi {
    pub filter: Filter,
    /// 열려 있으면 모든 키를 폼이 받는다
    pub form: Option<Form>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Global,
    Project,
    Plugin,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Global, Filter::Project, Filter::Plugin];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "전체",
            Filter::Global => "전역",
            Filter::Project => "프로젝트",
            Filter::Plugin => "플러그인",
        }
    }

    pub fn matches(self, source: &Source) -> bool {
        match self {
            Filter::All => true,
            Filter::Global => *source == Source::Global,
            Filter::Project => matches!(source, Source::Project | Source::Parent | Source::Local),
            Filter::Plugin => source.is_plugin(),
        }
    }

    fn next(self) -> Filter {
        let i = Filter::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Filter::ALL[(i + 1) % Filter::ALL.len()]
    }
}

/// 내가 만들고 옮길 수 있는 범위.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Project,
}

impl Scope {
    pub fn of(source: &Source) -> Option<Scope> {
        match source {
            Source::Global => Some(Scope::Global),
            Source::Project => Some(Scope::Project),
            _ => None,
        }
    }

    pub fn other(self) -> Scope {
        match self {
            Scope::Global => Scope::Project,
            Scope::Project => Scope::Global,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Scope::Global => "[G]",
            Scope::Project => "[P]",
        }
    }

    pub fn root(self, cwd: &Path, home: &Path) -> PathBuf {
        match self {
            Scope::Global => home.join(".claude"),
            Scope::Project => cwd.join(".claude"),
        }
    }

    pub fn source(self) -> Source {
        match self {
            Scope::Global => Source::Global,
            Scope::Project => Source::Project,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Kind,
    Name,
    Scope,
    Desc,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Field::Kind => "종류",
            Field::Name => "이름",
            Field::Scope => "범위",
            Field::Desc => "설명",
        }
    }
}

pub enum FormMode {
    New,
    Copy { src: Item },
}

pub struct Form {
    pub mode: FormMode,
    pub kind: ItemKind,
    pub name: String,
    pub scope: Scope,
    pub desc: String,
    pub focus: Field,
}

pub const KINDS: [ItemKind; 3] = [ItemKind::Skill, ItemKind::Command, ItemKind::Agent];

pub fn kind_word(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Skill => "skill",
        ItemKind::Command => "command",
        ItemKind::Agent => "agent",
    }
}

impl Form {
    fn new_item() -> Form {
        Form {
            mode: FormMode::New,
            kind: ItemKind::Skill,
            name: String::new(),
            scope: Scope::Global,
            desc: String::new(),
            focus: Field::Name,
        }
    }

    fn copy_of(src: &Item) -> Form {
        let scope = Scope::of(&src.source)
            .map(Scope::other)
            .unwrap_or(Scope::Global);
        Form {
            kind: src.kind,
            name: base_name(src.kind, &src.path),
            scope,
            desc: String::new(),
            focus: Field::Name,
            mode: FormMode::Copy { src: src.clone() },
        }
    }

    pub fn fields(&self) -> &'static [Field] {
        match self.mode {
            FormMode::New => &[Field::Kind, Field::Name, Field::Scope, Field::Desc],
            FormMode::Copy { .. } => &[Field::Name, Field::Scope],
        }
    }

    /// 만들어질 파일 (스킬은 SKILL.md).
    pub fn target_file(&self, cwd: &Path, home: &Path) -> PathBuf {
        item_path(self.kind, &self.scope.root(cwd, home), &self.name)
    }

    /// 만들어질 단위 (스킬은 폴더).
    pub fn target_unit(&self, cwd: &Path, home: &Path) -> PathBuf {
        unit_of(self.kind, &self.target_file(cwd, home))
    }

    /// 지금 값으로 만들 수 없는 이유.
    pub fn error(&self, cwd: &Path, home: &Path) -> Option<String> {
        if let Err(why) = check_name(self.kind, &self.name) {
            return Some(why.into());
        }
        let unit = self.target_unit(cwd, home);
        if unit.exists() {
            return Some(format!("이미 있는 이름이에요: {}", tilde(&unit, home)));
        }
        None
    }

    /// 대상 파일에 들어갈 내용. 복제는 원본에서 frontmatter 의 name 만 바꾼다.
    pub fn content(&self) -> String {
        match &self.mode {
            FormMode::New => template(self.kind, &self.name, &self.desc),
            FormMode::Copy { src } => {
                let text = fs::read_to_string(&src.path).unwrap_or_default();
                set_fm_name(&text, &self.name)
            }
        }
    }

    fn step_focus(&mut self, delta: isize) {
        let fields = self.fields();
        let i = fields.iter().position(|f| *f == self.focus).unwrap_or(0) as isize;
        let n = fields.len() as isize;
        self.focus = fields[((i + delta).rem_euclid(n)) as usize];
    }

    fn cycle(&mut self, delta: isize) {
        match self.focus {
            Field::Kind => {
                let i = KINDS.iter().position(|k| *k == self.kind).unwrap_or(0) as isize;
                self.kind = KINDS[((i + delta).rem_euclid(3)) as usize];
            }
            Field::Scope => self.scope = self.scope.other(),
            _ => {}
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self.focus {
            Field::Name => Some(&mut self.name),
            Field::Desc => Some(&mut self.desc),
            _ => None,
        }
    }
}

// ── 경로 · 내용 규칙 (순수 함수) ──────────────────────────

/// skill → `<root>/skills/<name>/SKILL.md`, command → `<root>/commands/<name>.md`, agent → `<root>/agents/<name>.md`
pub fn item_path(kind: ItemKind, root: &Path, name: &str) -> PathBuf {
    match kind {
        ItemKind::Skill => root.join("skills").join(name).join("SKILL.md"),
        ItemKind::Command => root.join("commands").join(format!("{name}.md")),
        ItemKind::Agent => root.join("agents").join(format!("{name}.md")),
    }
}

/// 옮기고 지우고 복사하는 단위. 스킬은 SKILL.md 가 든 폴더, 나머지는 파일.
pub fn unit_of(kind: ItemKind, path: &Path) -> PathBuf {
    match kind {
        ItemKind::Skill => path.parent().unwrap_or(path).to_path_buf(),
        _ => path.to_path_buf(),
    }
}

/// 경로에서 꺼낸 이름 (플러그인 접두어 없이). 스킬은 폴더 이름, 나머지는 파일 이름.
pub fn base_name(kind: ItemKind, path: &Path) -> String {
    let p = match kind {
        ItemKind::Skill => unit_of(kind, path),
        _ => path.with_extension(""),
    };
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn check_name(kind: ItemKind, name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("이름을 입력하세요");
    }
    if name.contains('/') || name.contains('\\') {
        return Err("이름에 / 는 쓸 수 없어요");
    }
    if name.chars().any(char::is_whitespace) {
        return Err("이름에 공백은 쓸 수 없어요 (- 를 쓰세요)");
    }
    if name.contains(':') {
        return Err("이름에 : 는 쓸 수 없어요 (플러그인 이름 구분에 쓰여요)");
    }
    if name.starts_with('.') || name.starts_with('_') {
        return Err("이름은 . 이나 _ 로 시작할 수 없어요");
    }
    if name.ends_with(".md") {
        return Err(".md 는 붙이지 않아도 돼요");
    }
    if name.chars().count() > 64 {
        return Err("이름은 64자까지예요");
    }
    if kind == ItemKind::Skill
        && !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("스킬 이름은 영문 소문자 · 숫자 · - 만 쓸 수 있어요");
    }
    Ok(())
}

/// YAML 한 줄 값. 특수 문자가 있으면 큰따옴표로 감싼다.
pub fn yaml_str(s: &str) -> String {
    let plain = !s.is_empty()
        && s.trim() == s
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.ends_with(':')
        && !s.starts_with([
            '-', '?', '[', ']', '{', '}', ',', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@',
            '`',
        ]);
    if plain {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

pub fn template(kind: ItemKind, name: &str, desc: &str) -> String {
    let desc = yaml_str(desc.trim());
    match kind {
        ItemKind::Skill => format!("---\nname: {name}\ndescription: {desc}\n---\n\n# {name}\n\n"),
        ItemKind::Command => format!("---\ndescription: {desc}\n---\n\n"),
        ItemKind::Agent => format!("---\nname: {name}\ndescription: {desc}\n---\n\n"),
    }
}

/// frontmatter 안의 `name:` 줄만 바꾼다. 없으면 그대로.
pub fn set_fm_name(text: &str, name: &str) -> String {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return text.to_string();
    };
    if first.trim() != "---" {
        return text.to_string();
    }
    let mut out = String::from(first);
    let mut in_fm = true;
    for line in lines {
        if in_fm && line.trim() == "---" {
            in_fm = false;
        } else if in_fm && line.starts_with("name:") {
            let nl = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push_str(&format!("name: {name}{nl}"));
            continue;
        }
        out.push_str(line);
    }
    out
}

/// 맨 앞 frontmatter 블록 (미리보기용).
pub fn front_matter_block(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return out;
    }
    out.push("---".into());
    for line in lines {
        out.push(line.to_string());
        if line.trim() == "---" {
            break;
        }
    }
    out
}

// ── 목록 (필터 적용) ──────────────────────────────────────

/// 필터에 맞는 항목의 `snap.items` 인덱스.
pub fn visible(app: &App) -> Vec<usize> {
    let f = app.items_ui.filter;
    app.snap
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| f.matches(&it.source))
        .map(|(i, _)| i)
        .collect()
}

pub fn current(app: &App) -> Option<&Item> {
    let v = visible(app);
    v.get(app.selected()).and_then(|&i| app.snap.items.get(i))
}

// ── 키 ────────────────────────────────────────────────────

pub fn on_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    if app.items_ui.form.is_some() {
        form_key(app, key);
        return Some(Action::None);
    }
    let n = visible(app).len();
    if app.selected() >= n {
        app.select(n.saturating_sub(1));
    }
    let nav = |app: &mut App, to: usize| {
        app.status = None;
        app.select(to.min(n.saturating_sub(1)));
        Some(Action::None)
    };
    let sel = app.selected();
    match key.code {
        KeyCode::Char('n') => {
            app.items_ui.form = Some(Form::new_item());
            app.status = None;
            Some(Action::None)
        }
        KeyCode::Char('c') => {
            match current(app) {
                Some(it) => {
                    app.items_ui.form = Some(Form::copy_of(it));
                    app.status = None;
                }
                None => app.status = Some("고른 항목이 없어요".into()),
            }
            Some(Action::None)
        }
        KeyCode::Char('m') => {
            ask_move(app);
            Some(Action::None)
        }
        KeyCode::Char('x') => {
            ask_trash(app);
            Some(Action::None)
        }
        KeyCode::Char('s') => {
            app.items_ui.filter = app.items_ui.filter.next();
            app.select(0);
            app.status = Some(format!("필터: {}", app.items_ui.filter.label()));
            Some(Action::None)
        }
        KeyCode::Char('e') => Some(edit(app)),
        KeyCode::Down | KeyCode::Char('j') => nav(app, sel + 1),
        KeyCode::Up | KeyCode::Char('k') => nav(app, sel.saturating_sub(1)),
        KeyCode::PageDown => nav(app, sel + 10),
        KeyCode::PageUp => nav(app, sel.saturating_sub(10)),
        KeyCode::Home | KeyCode::Char('g') => nav(app, 0),
        KeyCode::End | KeyCode::Char('G') => nav(app, n.saturating_sub(1)),
        _ => None,
    }
}

pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.items_ui.form.is_some() {
        return vec![
            ("tab", "칸 이동"),
            ("←/→", "고르기"),
            ("enter", "확인"),
            ("esc", "닫기"),
        ];
    }
    vec![
        ("n", "새로"),
        ("c", "복제"),
        ("m", "G↔P"),
        ("x", "휴지통"),
        ("s", "필터"),
    ]
}

fn form_key(app: &mut App, key: KeyEvent) {
    let Some(form) = app.items_ui.form.as_mut() else {
        return;
    };
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => {
            app.items_ui.form = None;
            app.status = Some("닫았어요".into());
        }
        KeyCode::Enter => submit(app),
        KeyCode::Tab | KeyCode::Down => form.step_focus(1),
        KeyCode::BackTab | KeyCode::Up => form.step_focus(-1),
        KeyCode::Left => form.cycle(-1),
        KeyCode::Right => form.cycle(1),
        KeyCode::Char(' ') if matches!(form.focus, Field::Kind | Field::Scope) => form.cycle(1),
        KeyCode::Char('g' | 'G') if form.focus == Field::Scope => form.scope = Scope::Global,
        KeyCode::Char('p' | 'P') if form.focus == Field::Scope => form.scope = Scope::Project,
        KeyCode::Char('u') if ctrl => {
            if let Some(t) = form.text_mut() {
                t.clear();
            }
        }
        KeyCode::Backspace => {
            if let Some(t) = form.text_mut() {
                t.pop();
            }
        }
        KeyCode::Char(c) if !ctrl => {
            if let Some(t) = form.text_mut() {
                t.push(c);
            }
        }
        _ => {}
    }
}

fn submit(app: &mut App) {
    let (cwd, home) = (app.cwd.clone(), app.snap.home.clone());
    let Some(form) = app.items_ui.form.as_ref() else {
        return;
    };
    if let Some(why) = form.error(&cwd, &home) {
        app.status = Some(why);
        return;
    }
    let file = form.target_file(&cwd, &home);
    let unit = form.target_unit(&cwd, &home);
    let content = form.content();
    let short = |p: &Path| crate::ui::short_path(p, &cwd, &home);
    let what = format!("{} {}", kind_word(form.kind), form.name);

    match &form.mode {
        FormMode::New => {
            let mut body = vec![
                Line::from(vec![
                    Span::styled("만들 파일  ", fg(MUTED)),
                    Span::styled(short(&file), fg(TEXT)),
                ]),
                Line::default(),
            ];
            body.extend(
                content
                    .lines()
                    .map(|l| Line::styled(l.to_string(), fg(GREEN))),
            );
            body.push(Line::default());
            body.push(Line::styled("저장하면 바로 $EDITOR 로 열어요", fg(MUTED)));
            app.confirm(
                format!("새로 만들기: {what}"),
                body,
                "만들기",
                Pending::Write {
                    path: file.clone(),
                    content,
                },
            );
            app.after_yes = Some(Action::Edit(file));
        }
        FormMode::Copy { src } => {
            let from = unit_of(src.kind, &src.path);
            let original = fs::read_to_string(&src.path).unwrap_or_default();
            let replace = (content != original).then(|| (file.clone(), content.clone()));
            let mut body = vec![
                Line::from(vec![
                    Span::styled("원본  ", fg(MUTED)),
                    Span::styled(short(&from), fg(TEXT)),
                ]),
                Line::from(vec![
                    Span::styled("대상  ", fg(MUTED)),
                    Span::styled(short(&unit), fg(TEXT)),
                ]),
            ];
            if from.is_dir() {
                body.push(Line::styled(
                    format!("폴더째 복사해요 (파일 {}개)", count_files(&from)),
                    fg(MUTED),
                ));
            }
            if replace.is_some() {
                body.push(Line::styled(
                    format!("frontmatter 의 name 을 {} 로 바꿔요", form.name),
                    fg(MUTED),
                ));
            }
            app.confirm(
                format!("복제: {what} {}", form.scope.badge()),
                body,
                "복사",
                Pending::Copy {
                    from,
                    to: unit,
                    replace,
                },
            );
        }
    }
    app.items_ui.form = None;
}

/// 플러그인 · 동기화 항목은 옮기거나 지우지 않는다. 내 항목이면 (범위, 단위 경로).
fn own_unit(app: &mut App, verb: &str) -> Option<(Item, Scope, PathBuf)> {
    let Some(it) = current(app).cloned() else {
        app.status = Some("고른 항목이 없어요".into());
        return None;
    };
    if it.source.is_plugin() {
        app.status = Some(format!("플러그인 항목은 {verb} 수 없어요 (c 복제만)"));
        return None;
    }
    if it.synced {
        app.status = Some(format!("동기화 스킬은 {verb} 수 없어요 (c 복제만)"));
        return None;
    }
    let Some(scope) = Scope::of(&it.source) else {
        app.status = Some(format!("{} 항목은 {verb} 수 없어요", it.source.label()));
        return None;
    };
    let unit = unit_of(it.kind, &it.path);
    Some((it, scope, unit))
}

fn ask_move(app: &mut App) {
    let Some((it, scope, unit)) = own_unit(app, "옮길") else {
        return;
    };
    let (cwd, home) = (app.cwd.clone(), app.snap.home.clone());
    let src_root = scope.root(&cwd, &home);
    let dst_root = scope.other().root(&cwd, &home);
    if src_root == dst_root {
        app.status = Some("이 폴더의 .claude 가 전역 ~/.claude 와 같아요".into());
        return;
    }
    let Ok(rel) = unit.strip_prefix(&src_root) else {
        app.status = Some(format!(
            "{} 밖의 파일이라 옮길 수 없어요",
            tilde(&src_root, &home)
        ));
        return;
    };
    let to = dst_root.join(rel);
    let short = |p: &Path| crate::ui::short_path(p, &cwd, &home);
    if to.exists() {
        app.status = Some(format!("옮길 자리에 이미 있어요: {}", short(&to)));
        return;
    }
    let mut body = vec![
        Line::from(vec![
            Span::styled("지금  ", fg(MUTED)),
            Span::styled(short(&unit), fg(TEXT)),
        ]),
        Line::from(vec![
            Span::styled("옮길 곳  ", fg(MUTED)),
            Span::styled(short(&to), fg(TEXT)),
        ]),
    ];
    if unit.is_dir() {
        body.push(Line::styled(
            format!("폴더째 옮겨요 (파일 {}개)", count_files(&unit)),
            fg(MUTED),
        ));
    }
    body.push(Line::styled("u 로 되돌릴 수 있어요", fg(MUTED)));
    let title = format!(
        "범위 이동 {} → {}: {}",
        scope.badge(),
        scope.other().badge(),
        it.name
    );
    app.confirm(title, body, "옮기기", Pending::Move { from: unit, to });
}

fn ask_trash(app: &mut App) {
    let Some((it, _, unit)) = own_unit(app, "지울") else {
        return;
    };
    let (cwd, home) = (app.cwd.clone(), app.snap.home.clone());
    let mut body = vec![Line::from(vec![
        Span::styled("휴지통으로  ", fg(MUTED)),
        Span::styled(crate::ui::short_path(&unit, &cwd, &home), fg(TEXT)),
    ])];
    if unit.is_dir() {
        body.push(Line::styled(
            format!("폴더째 옮겨요 (파일 {}개)", count_files(&unit)),
            fg(MUTED),
        ));
    }
    body.push(Line::styled(
        "~/.claude/claudemgr/trash/ 로 옮겨요. u 로 되돌릴 수 있어요",
        fg(MUTED),
    ));
    app.confirm(
        format!("휴지통으로: {}", it.name),
        body,
        "휴지통으로",
        Pending::Trash { path: unit },
    );
}

fn edit(app: &mut App) -> Action {
    match current(app) {
        Some(it) if it.source.is_plugin() => {
            app.status = Some("플러그인 파일은 고치지 않아요 (c 복제만)".into());
            Action::None
        }
        Some(it) => Action::Edit(it.path.clone()),
        None => {
            app.status = Some("고른 항목이 없어요".into());
            Action::None
        }
    }
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        count_files(&e.path())
                    } else {
                        1
                    }
                })
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_layout_rules() {
        let root = Path::new("/r/.claude");
        assert_eq!(
            item_path(ItemKind::Skill, root, "foo"),
            Path::new("/r/.claude/skills/foo/SKILL.md")
        );
        assert_eq!(
            item_path(ItemKind::Command, root, "foo"),
            Path::new("/r/.claude/commands/foo.md")
        );
        assert_eq!(
            item_path(ItemKind::Agent, root, "foo"),
            Path::new("/r/.claude/agents/foo.md")
        );
        assert_eq!(
            unit_of(ItemKind::Skill, &item_path(ItemKind::Skill, root, "foo")),
            Path::new("/r/.claude/skills/foo")
        );
        assert_eq!(
            base_name(ItemKind::Skill, Path::new("/p/skills/bar/SKILL.md")),
            "bar"
        );
        assert_eq!(
            base_name(ItemKind::Command, Path::new("/p/commands/sub/baz.md")),
            "baz"
        );
    }

    #[test]
    fn scope_roots() {
        let (cwd, home) = (Path::new("/w/proj"), Path::new("/h"));
        assert_eq!(Scope::Global.root(cwd, home), Path::new("/h/.claude"));
        assert_eq!(Scope::Project.root(cwd, home), Path::new("/w/proj/.claude"));
        assert_eq!(Scope::of(&Source::Plugin("x".into())), None);
    }

    #[test]
    fn name_validation() {
        assert!(check_name(ItemKind::Skill, "").is_err());
        assert!(check_name(ItemKind::Skill, "a/b").is_err());
        assert!(check_name(ItemKind::Skill, "a b").is_err());
        assert!(check_name(ItemKind::Skill, "a:b").is_err());
        assert!(check_name(ItemKind::Skill, "Foo").is_err());
        assert!(check_name(ItemKind::Command, "foo.md").is_err());
        assert!(check_name(ItemKind::Command, "Deploy_Now").is_ok());
        assert!(check_name(ItemKind::Skill, "my-skill-2").is_ok());
    }

    #[test]
    fn form_reports_existing_name() {
        let dir = std::env::temp_dir().join(format!("claudemgr-items-{}", std::process::id()));
        let home = dir.join("home");
        let cwd = dir.join("proj");
        fs::create_dir_all(home.join(".claude/skills/taken")).unwrap();
        let mut f = Form::new_item();
        f.name = "taken".into();
        assert!(f.error(&cwd, &home).unwrap().contains("이미 있는"));
        f.scope = Scope::Project;
        assert_eq!(f.error(&cwd, &home), None);
        assert_eq!(
            f.target_file(&cwd, &home),
            cwd.join(".claude/skills/taken/SKILL.md")
        );
        f.kind = ItemKind::Command;
        assert_eq!(
            f.target_unit(&cwd, &home),
            cwd.join(".claude/commands/taken.md")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn templates_and_yaml() {
        assert_eq!(
            template(ItemKind::Command, "x", "Run it"),
            "---\ndescription: Run it\n---\n\n"
        );
        assert!(template(ItemKind::Skill, "x", "a: b").contains("description: \"a: b\"\n"));
        assert!(template(ItemKind::Agent, "x", "").contains("description: \"\"\n"));
        assert_eq!(yaml_str("say \"hi\": now"), "\"say \\\"hi\\\": now\"");
        let fm = front_matter_block(&template(ItemKind::Skill, "x", "d"));
        assert_eq!(fm, vec!["---", "name: x", "description: d", "---"]);
    }

    #[test]
    fn rename_only_touches_front_matter() {
        let text = "---\nname: old\ndescription: d\n---\nname: keep\n";
        assert_eq!(
            set_fm_name(text, "new"),
            "---\nname: new\ndescription: d\n---\nname: keep\n"
        );
        assert_eq!(set_fm_name("no fm\nname: a\n", "b"), "no fm\nname: a\n");
    }

    #[test]
    fn filters() {
        assert!(Filter::All.matches(&Source::Global));
        assert!(Filter::Plugin.matches(&Source::Plugin("p".into())));
        assert!(!Filter::Global.matches(&Source::Project));
        assert_eq!(Filter::Plugin.next(), Filter::All);
    }
}
