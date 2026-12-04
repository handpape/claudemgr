//! 파일을 바꾸는 일은 모두 여기를 거친다.
//! - 쓰기 전에 원본을 `~/.claude/claudemgr/backups/` 에 백업하고, 임시 파일에 쓴 뒤 이름을 바꾼다.
//! - 지우기는 `~/.claude/claudemgr/trash/` 로 옮긴다.
//! - 모든 변경은 `Change` 로 돌려주어 `undo` 로 되돌릴 수 있다.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

pub fn data_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".claude/claudemgr")
}

fn stamp() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}-{:03}", d.as_secs(), d.subsec_millis())
}

/// `/a/b/c.md` → `a%b%c.md` : 백업 · 휴지통 안에서 원래 위치를 알 수 있게.
fn flat_name(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches('/')
        .replace('/', "%")
}

/// 되돌리기 한 칸.
#[derive(Clone, Debug)]
pub enum Change {
    /// 파일을 썼다. `backup` 이 None 이면 새로 만든 파일.
    Wrote {
        path: PathBuf,
        backup: Option<PathBuf>,
    },
    /// 휴지통으로 옮겼다.
    Trashed { from: PathBuf, to: PathBuf },
    /// 다른 위치로 옮겼다 (범위 이동 등).
    Moved { from: PathBuf, to: PathBuf },
    /// 복사해 새로 만들었다 (파일이나 폴더). 되돌리면 `to` 를 휴지통으로.
    Copied { from: PathBuf, to: PathBuf },
}

impl Change {
    pub fn describe(&self) -> String {
        match self {
            Change::Wrote {
                path,
                backup: Some(_),
            } => format!("저장: {}", path.display()),
            Change::Wrote { path, backup: None } => format!("새로 만듦: {}", path.display()),
            Change::Trashed { from, .. } => format!("휴지통으로: {}", from.display()),
            Change::Moved { from, to } => format!("옮김: {} → {}", from.display(), to.display()),
            Change::Copied { from, to } => format!("복사: {} → {}", from.display(), to.display()),
        }
    }
}

/// 백업한 뒤 원자적으로 쓴다. 상위 폴더가 없으면 만든다.
pub fn write_file(path: &Path, content: &str) -> Result<Change> {
    let backup = if path.exists() {
        let b = data_dir()
            .join("backups")
            .join(format!("{}.{}", flat_name(path), stamp()));
        fs::create_dir_all(b.parent().unwrap_or(Path::new("/")))?;
        fs::copy(path, &b).with_context(|| format!("백업 실패: {}", path.display()))?;
        Some(b)
    } else {
        None
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.claudemgr-tmp"));
    fs::write(&tmp, content).with_context(|| format!("쓰기 실패: {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("쓰기 실패: {}", path.display()))?;
    Ok(Change::Wrote {
        path: path.to_path_buf(),
        backup,
    })
}

/// 파일이나 폴더를 휴지통으로 옮긴다.
pub fn trash(path: &Path) -> Result<Change> {
    if !path.exists() {
        bail!("없는 경로: {}", path.display());
    }
    let to = data_dir().join("trash").join(stamp()).join(flat_name(path));
    move_path(path, &to)?;
    Ok(Change::Trashed {
        from: path.to_path_buf(),
        to,
    })
}

/// 다른 위치로 옮긴다. 대상이 이미 있으면 거절한다.
pub fn move_to(from: &Path, to: &Path) -> Result<Change> {
    if to.exists() {
        bail!("이미 있음: {}", to.display());
    }
    move_path(from, to)?;
    Ok(Change::Moved {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
    })
}

/// 파일이나 폴더를 통째로 복사한다. 대상이 이미 있으면 거절한다.
/// `replace` 가 있으면 복사한 뒤 그 파일(대상 안의 경로)의 내용을 바꾼다 — 이름을 바꿔 복사할 때 frontmatter 고치기.
pub fn copy_to(from: &Path, to: &Path, replace: Option<(&Path, &str)>) -> Result<Change> {
    if !from.exists() {
        bail!("없는 경로: {}", from.display());
    }
    if to.exists() {
        bail!("이미 있음: {}", to.display());
    }
    if to.starts_with(from) {
        bail!("자기 안으로는 복사할 수 없어요: {}", to.display());
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    let done = copy_recursive(from, to).and_then(|()| match replace {
        Some((path, content)) => {
            anyhow::ensure!(
                path.starts_with(to),
                "복사한 곳 밖의 파일: {}",
                path.display()
            );
            fs::write(path, content).with_context(|| format!("쓰기 실패: {}", path.display()))
        }
        None => Ok(()),
    });
    if let Err(e) = done {
        // 반쯤 만든 복사본은 남기지 않는다
        let _ = if to.is_dir() {
            fs::remove_dir_all(to)
        } else {
            fs::remove_file(to)
        };
        return Err(e);
    }
    Ok(Change::Copied {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
    })
}

pub fn undo(change: &Change) -> Result<String> {
    match change {
        Change::Wrote {
            path,
            backup: Some(b),
        } => {
            fs::copy(b, path).with_context(|| format!("되돌리기 실패: {}", path.display()))?;
            Ok(format!("되돌림: {}", path.display()))
        }
        Change::Wrote { path, backup: None } => {
            trash(path)?;
            Ok(format!("새로 만든 파일을 휴지통으로: {}", path.display()))
        }
        Change::Trashed { from, to } | Change::Moved { from, to } => {
            if from.exists() {
                bail!("원래 자리에 이미 있음: {}", from.display());
            }
            move_path(to, from)?;
            Ok(format!("원래 자리로: {}", from.display()))
        }
        Change::Copied { to, .. } => {
            trash(to)?;
            Ok(format!("복사본을 휴지통으로: {}", to.display()))
        }
    }
}

/// rename 이 안 되면 (다른 디스크) 복사 후 지운다.
fn move_path(from: &Path, to: &Path) -> Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_recursive(from, to)?;
    if from.is_dir() {
        fs::remove_dir_all(from)?;
    } else {
        fs::remove_file(from)?;
    }
    Ok(())
}

fn copy_recursive(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        fs::copy(from, to).with_context(|| format!("복사 실패: {}", from.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claudemgr-test-{name}-{}", stamp()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_then_undo_restores_original() {
        let dir = temp_dir("write");
        let f = dir.join("CLAUDE.md");
        fs::write(&f, "old").unwrap();
        let change = write_file(&f, "new").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "new");
        undo(&change).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "old");
    }

    #[test]
    fn move_then_undo_moves_back() {
        let dir = temp_dir("move");
        let a = dir.join("a.md");
        let b = dir.join("sub/b.md");
        fs::write(&a, "x").unwrap();
        let change = move_to(&a, &b).unwrap();
        assert!(!a.exists() && b.exists());
        undo(&change).unwrap();
        assert!(a.exists() && !b.exists());
    }

    #[test]
    fn copy_dir_with_replace_then_undo() {
        let dir = temp_dir("copy");
        let src = dir.join("g/skills/foo");
        fs::create_dir_all(src.join("refs")).unwrap();
        fs::write(src.join("SKILL.md"), "---\nname: foo\n---\n").unwrap();
        fs::write(src.join("refs/a.txt"), "a").unwrap();
        let dst = dir.join("p/skills/bar");
        let change = copy_to(
            &src,
            &dst,
            Some((&dst.join("SKILL.md"), "---\nname: bar\n---\n")),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(dst.join("SKILL.md")).unwrap(),
            "---\nname: bar\n---\n"
        );
        assert_eq!(fs::read_to_string(dst.join("refs/a.txt")).unwrap(), "a");
        // 원본은 그대로
        assert_eq!(
            fs::read_to_string(src.join("SKILL.md")).unwrap(),
            "---\nname: foo\n---\n"
        );
        // 이미 있으면 거절
        assert!(copy_to(&src, &dst, None).is_err());
        // undo 는 복사본만 치운다 (휴지통 위치는 홈 아래라 여기서는 Change 만 확인)
        assert!(matches!(change, Change::Copied { .. }));
    }

    #[test]
    fn copy_file_refuses_replace_outside_target() {
        let dir = temp_dir("copy-out");
        let src = dir.join("a.md");
        fs::write(&src, "x").unwrap();
        let dst = dir.join("b.md");
        assert!(copy_to(&src, &dst, Some((&dir.join("c.md"), "y"))).is_err());
        assert!(!dst.exists(), "실패하면 반쯤 만든 복사본을 지운다");
    }
}
