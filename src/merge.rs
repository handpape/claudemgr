//! Claude Code 가 여러 settings 파일을 합치는 규칙 (code.claude.com/docs/en/settings).
//!
//! - 우선순위: 관리 정책 > 로컬(.claude/settings.local.json) > 프로젝트(.claude/settings.json) > 사용자 전역.
//! - 단일 값은 우선순위가 높은 범위의 값이 이긴다.
//! - 목록(`permissions.allow` 등)은 고르지 않고 모든 범위의 항목을 합친다(중복 제거).
//! - 예외: `fallbackModel`, `modelPicker` 는 값 전체를 한 범위에서 가져온다.
//!   `availableModels` 는 관리 정책에 있으면 그 목록만 쓴다.
//! - 안에 키가 있는 값(`permissions`, `env`, `hooks` …)은 키 단위로 내려가며 같은 규칙을 적용한다.
//!   (`env` · `hooks` 의 합치기 방식은 문서에 명시가 없어, 위 규칙을 그대로 따른 것으로 본다.)

use serde_json::Value;

use crate::model::Source;

/// 값 전체를 우선순위 높은 한 범위에서 가져오는 키 (점으로 이은 경로).
const WHOLE_VALUE_KEYS: [&str; 2] = ["fallbackModel", "modelPicker"];

/// 우선순위가 낮은 `lo` 위에 높은 `hi` 를 얹는다. `path` 는 `permissions.allow` 같은 키 경로.
pub fn merge_value(lo: &Value, hi: &Value, path: &str, hi_source: &Source) -> Value {
    if WHOLE_VALUE_KEYS.contains(&path)
        || (path == "availableModels" && *hi_source == Source::Managed)
    {
        return hi.clone();
    }
    match (lo, hi) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                let child = join(path, k);
                let merged = match a.get(k) {
                    Some(old) => merge_value(old, v, &child, hi_source),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        (Value::Array(a), Value::Array(b)) => {
            let mut out = a.clone();
            for v in b {
                if !out.contains(v) {
                    out.push(v.clone());
                }
            }
            Value::Array(out)
        }
        _ => hi.clone(),
    }
}

pub fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// 경로 한 칸: 객체의 키 또는 배열의 위치.
#[derive(Clone, Debug)]
pub enum Seg {
    Key(String),
    Index(usize),
}

pub fn get_path<'a>(value: &'a Value, path: &[Seg]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, seg| match seg {
        Seg::Key(k) => v.get(k),
        Seg::Index(i) => v.get(*i),
    })
}

/// 합친 결과의 한 값이 어느 범위에서 왔는지.
/// - 목록의 항목: 그 항목을 가진 범위 모두.
/// - 단일 값: 이긴 범위 하나와, 다른 값을 가졌다가 밀린 범위들.
pub struct Origin {
    pub from: Vec<Source>,
    pub overridden: Vec<Source>,
}

/// `layers` 는 낮은 우선순위부터. `parent` 는 이 값을 담은 배열의 경로(배열 항목일 때).
pub fn origin(layers: &[(Source, Value)], path: &[Seg], value: &Value) -> Origin {
    if let Some((Seg::Index(_), parent)) = path.split_last() {
        let from = layers
            .iter()
            .filter(|(_, v)| {
                get_path(v, parent)
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.contains(value))
            })
            .map(|(s, _)| s.clone())
            .collect();
        return Origin {
            from,
            overridden: Vec::new(),
        };
    }
    // 최종 값과 같은 값을 가진 범위 중 가장 높은 곳이 이긴 범위 (보안 예외로 낮은 범위가 이길 수도 있다)
    let defined: Vec<&(Source, Value)> = layers
        .iter()
        .filter(|(_, v)| get_path(v, path).is_some())
        .collect();
    let winner = defined
        .iter()
        .rev()
        .find(|(_, v)| get_path(v, path) == Some(value));
    let overridden = defined
        .iter()
        .filter(|(_, v)| get_path(v, path) != Some(value))
        .map(|(s, _)| s.clone())
        .collect();
    Origin {
        from: winner.map(|(s, _)| s.clone()).into_iter().collect(),
        overridden,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn merge_all(layers: &[(Source, Value)], key: &str) -> Value {
        let mut it = layers.iter();
        let first = it.next().unwrap().1.clone();
        it.fold(first, |acc, (s, v)| merge_value(&acc, v, key, s))
    }

    #[test]
    fn lists_merge_across_scopes_without_duplicates() {
        let layers = [
            (
                Source::Global,
                json!({"allow": ["Read", "Bash(ls)"], "deny": ["WebFetch"]}),
            ),
            (Source::Project, json!({"allow": ["Bash(ls)", "Edit"]})),
        ];
        let merged = merge_all(&layers, "permissions");
        assert_eq!(
            merged,
            json!({"allow": ["Read", "Bash(ls)", "Edit"], "deny": ["WebFetch"]})
        );
    }

    #[test]
    fn scalars_take_the_higher_scope() {
        let merged = merge_value(
            &json!({"defaultMode": "plan"}),
            &json!({"defaultMode": "acceptEdits"}),
            "permissions",
            &Source::Local,
        );
        assert_eq!(merged, json!({"defaultMode": "acceptEdits"}));
    }

    #[test]
    fn whole_value_keys_are_not_merged() {
        let merged = merge_value(
            &json!(["a", "b"]),
            &json!(["c"]),
            "fallbackModel",
            &Source::Project,
        );
        assert_eq!(merged, json!(["c"]));
        let managed = merge_value(
            &json!(["a"]),
            &json!(["m"]),
            "availableModels",
            &Source::Managed,
        );
        assert_eq!(managed, json!(["m"]));
        let user = merge_value(
            &json!(["a"]),
            &json!(["b"]),
            "availableModels",
            &Source::Project,
        );
        assert_eq!(user, json!(["a", "b"]));
    }

    #[test]
    fn origin_of_list_items_and_scalars() {
        let layers = vec![
            (
                Source::Global,
                json!({"allow": ["Read"], "defaultMode": "plan"}),
            ),
            (
                Source::Project,
                json!({"allow": ["Read", "Edit"], "defaultMode": "acceptEdits"}),
            ),
        ];
        let item = origin(
            &layers,
            &[Seg::Key("allow".into()), Seg::Index(0)],
            &json!("Read"),
        );
        assert_eq!(item.from, vec![Source::Global, Source::Project]);
        let mode = origin(
            &layers,
            &[Seg::Key("defaultMode".into())],
            &json!("acceptEdits"),
        );
        assert_eq!(mode.from, vec![Source::Project]);
        assert_eq!(mode.overridden, vec![Source::Global]);
    }
}
