//! 저장 전 확인 창에 넣을 unified diff.

use ratatui::text::{Line, Span};
use similar::{ChangeTag, TextDiff};

use super::fg;
use super::theme::*;

/// (색칠한 줄들, 추가 줄 수, 삭제 줄 수)
pub fn diff_lines(old: &str, new: &str) -> (Vec<Line<'static>>, usize, usize) {
    let diff = TextDiff::from_lines(old, new);
    let mut lines = Vec::new();
    let (mut added, mut removed) = (0, 0);
    for hunk in diff.unified_diff().context_radius(2).iter_hunks() {
        lines.push(Line::styled(hunk.header().to_string(), fg(MUTED)));
        for change in hunk.iter_changes() {
            let text = change.value().trim_end_matches('\n').to_string();
            let (sign, color) = match change.tag() {
                ChangeTag::Insert => {
                    added += 1;
                    ("+", GREEN)
                }
                ChangeTag::Delete => {
                    removed += 1;
                    ("-", RED)
                }
                ChangeTag::Equal => (" ", DIM),
            };
            lines.push(Line::from(vec![Span::styled(
                format!("{sign}{text}"),
                fg(color),
            )]));
        }
    }
    (lines, added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_added_and_removed_lines() {
        let (_, added, removed) = diff_lines("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!((added, removed), (2, 1));
    }
}
