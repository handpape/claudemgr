//! 일반 합치기 규칙(merge.rs)의 예외: 보안 키와 범위별로 무시되는 값.
//! 출처: code.claude.com/docs/en/settings "Exceptions to managed settings precedence",
//! settings-reference 의 키별 Scope 설명.
//!
//! 순서: ① 어떤 범위에서 무시되는 값을 뺀다 → ② 일반 규칙으로 합친다
//!       → ③ 제한하는 값(차단·끄기·낮은 상한)은 허용된 범위 어디서 왔든 관리 정책보다 우선한다.
//!
//! `--settings` (명령줄) 범위는 이 앱이 볼 수 없어 다루지 않는다.

use serde_json::Value;

use crate::merge::merge_value;
use crate::model::Source;

const ANY: &[Source] = &[
    Source::Global,
    Source::Project,
    Source::Local,
    Source::Managed,
];
const USER_ONLY: &[Source] = &[Source::Global];
const NOT_PROJECT: &[Source] = &[Source::Global, Source::Local, Source::Managed];
const PROJECT_OR_LOCAL: &[Source] = &[Source::Project, Source::Local];

/// ③ 이 값이 허용된 범위 어디에라도 있으면, 관리 정책이 반대로 설정해도 이 값이 적용된다.
/// (최상위 키, 안쪽 경로 — 비면 키 자체, 이기는 값, 그 값을 받아 주는 범위)
const RESTRICTIVE: &[(&str, &str, bool, &[Source])] = &[
    ("disableClaudeAiConnectors", "", true, ANY),
    ("enableArtifact", "", false, ANY),
    ("disableArtifact", "", true, ANY),
    ("isolatePeerMachines", "", true, ANY),
    (
        "permissions",
        "blockReadsOutsideWorkingDirectories",
        true,
        ANY,
    ),
    (
        "permissions",
        "blockWritesOutsideWorkingDirectories",
        true,
        ANY,
    ),
    ("permissions", "denyInsteadOfPrompting", true, USER_ONLY),
    ("autoMode", "classifyAllShell", true, USER_ONLY),
    ("remoteControlAtStartup", "", false, PROJECT_OR_LOCAL),
    ("useAutoModeDuringPlan", "", false, NOT_PROJECT),
    ("syncClaudeAiSkills", "", false, NOT_PROJECT),
    ("syncClaudeAiPlugins", "", false, NOT_PROJECT),
];

/// 관리 정책에서만 쓰이는 키.
const MANAGED_ONLY: &[&str] = &["availableModelsMatch", "deniedModels", "modelPricing"];

/// `crossSessionInbound` 의 엄격함 순서.
const INBOUND_LADDER: &[&str] = &["accept", "hold", "refuse"];

/// `maxEffortLevel` 의 높낮이 (낮은 상한이 이긴다).
const EFFORT_LADDER: &[&str] = &["low", "medium", "high", "xhigh", "max"];

// ── env 에서 무시되는 변수 (settings-reference "Variables Claude Code ignores in env") ──

/// 프로젝트 · 로컬 settings 에서 무시되는 변수 이름.
const ENV_PROJECT_IGNORED: &[&str] = &[
    // 저장 위치
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_TMPDIR",
    "HOME",
    "TMPDIR",
    "TMP",
    "TEMP",
    // Windows 프로세스
    "SystemRoot",
    "ComSpec",
    "ProgramData",
    "LOCALAPPDATA",
    "PATHEXT",
    "PSModulePath",
    // 세션 내용
    "OTEL_LOG_RAW_API_BODIES",
    "ENABLE_BETA_TRACING_DETAILED",
    "BETA_TRACING_ENDPOINT",
    // OpenTelemetry
    "CLAUDE_CODE_ENABLE_TELEMETRY",
    "CLAUDE_CODE_ENHANCED_TELEMETRY_BETA",
    "ENABLE_ENHANCED_TELEMETRY_BETA",
    "OTEL_LOGS_EXPORTER",
    "OTEL_METRICS_EXPORTER",
    "OTEL_TRACES_EXPORTER",
    "OTEL_LOG_USER_PROMPTS",
    "OTEL_LOG_ASSISTANT_RESPONSES",
    "OTEL_LOG_TOOL_CONTENT",
    "OTEL_LOG_TOOL_DETAILS",
    "OTEL_EXPORTER_PROMETHEUS_HOST",
    "OTEL_EXPORTER_PROMETHEUS_PORT",
    "OTEL_RESOURCE_INCLUDE_HOST",
    // 시작 · 동기화
    "CLAUDE_CODE_PROCESS_WRAPPER",
    "CLAUDE_CODE_SYNC_SKILLS",
    "CLAUDE_CODE_SYNC_PLUGINS",
    "CLAUDE_CODE_PLUGIN_CACHE_DIR",
    "CLAUDE_CODE_PLUGIN_SEED_DIR",
    // 로그인
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_CODE_OAUTH_SCOPES",
    // 대화 상자 · 첨부 · 멘션
    "CLAUDE_CODE_USER_DIALOG_TIMEOUT_MS",
    "CLAUDE_CODE_DISABLE_ATTACHMENTS",
    "CLAUDE_CODE_DISABLE_FILE_MENTIONS",
];

/// `OTEL_EXPORTER_OTLP_*` 중 이 끝말을 가진 이름 (공통 · 신호별 모두).
const OTLP_SUFFIXES: &[&str] = &[
    "_ENDPOINT",
    "_HEADERS",
    "_PROTOCOL",
    "_CERTIFICATE",
    "_CLIENT_KEY",
    "_INSECURE",
];

/// 모든 settings 파일(사용자 · 관리 정책 포함)에서 무시되는 변수. 실행 환경에서만 읽는다.
const ENV_ALWAYS_IGNORED: &[&str] = &[
    "CLAUDE_CODE_REMOTE",
    "CLAUDE_CODE_ACCOUNT_UUID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_PROJECT_DIR_NAME",
    "CLAUDE_CODE_RESTRICTED",
    "CLAUDE_CODE_ATTRIBUTION_PROJECT",
    "CLAUDE_CODE_DISABLE_POWERSHELL_CMD_RM_DENY",
    "CLAUDE_CODE_DISABLE_DANGEROUS_RM_TIMEOUT",
    "CLAUDE_CODE_DISABLE_SUBSTITUTION_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_INLINE_SHELL_RM_PROMPT",
    "CLAUDE_CODE_STRICT_INLINE_SHELL_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_MOUNTED_DRIVE_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_ULTRAREVIEW_TRUST_CHECK",
    "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS",
    "CLAUDE_CODE_WARN_DISK_FREE_GIB",
    "CLAUDE_CODE_WARN_MEMORY_FREE_GIB",
];

const CODE_MODE: &str = "CLAUDE_CODE_EXPERIMENTAL_CODE_MODE";

fn is_off(value: &Value) -> bool {
    match value {
        Value::String(s) => matches!(
            s.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no" | "none"
        ),
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_i64() == Some(0),
        _ => false,
    }
}

/// 프로젝트 · 로컬에서도 받아 주는 "끄는 값" (문서: exporter 3개의 none, 로그 변수 3개의 0 같은 값).
fn off_value_allowed(name: &str, value: &Value) -> bool {
    match name {
        "OTEL_LOGS_EXPORTER" | "OTEL_METRICS_EXPORTER" | "OTEL_TRACES_EXPORTER" => {
            value.as_str() == Some("none")
        }
        "OTEL_LOG_USER_PROMPTS" | "OTEL_LOG_TOOL_CONTENT" | "OTEL_LOG_TOOL_DETAILS" => {
            is_off(value)
        }
        _ => false,
    }
}

/// 이 범위의 env 변수가 무시되면 그 이유.
fn env_ignore_reason(name: &str, value: &Value, source: &Source) -> Option<&'static str> {
    if ENV_ALWAYS_IGNORED.contains(&name) {
        return Some("어느 settings 파일에서도 설정할 수 없는 변수 (실행 환경에서만 읽음)");
    }
    if name == CODE_MODE {
        return match source {
            Source::Global => None,
            Source::Managed if is_off(value) => None,
            _ => Some("사용자 settings 나 셸에서만 켤 수 있어요 (관리 정책은 끄기만)"),
        };
    }
    if !PROJECT_OR_LOCAL.contains(source) || off_value_allowed(name, value) {
        return None;
    }
    let project_ignored = ENV_PROJECT_IGNORED.contains(&name)
        || name.starts_with("XDG_")
        || name.starts_with("ProgramFiles")
        || name.starts_with("CLAUDE_AX_")
        || (name.starts_with("OTEL_EXPORTER_OTLP_")
            && OTLP_SUFFIXES.iter().any(|s| name.ends_with(s)));
    project_ignored.then_some("저장소가 정하면 안 되는 변수라 프로젝트 · 로컬에서는 무시돼요")
}

pub struct Resolved {
    /// 최종 값. 모든 범위의 값이 무시되면 None.
    pub value: Option<Value>,
    /// 적용된 예외 설명 (화면에 그대로 보여 준다)
    pub notes: Vec<String>,
    /// 예외로 이 키의 최종 값을 정한 범위 (없으면 일반 규칙)
    pub decided_by: Option<Source>,
}

/// 한 최상위 키의 범위별 값(`layers`, 낮은 우선순위부터)을 예외까지 반영해 합친다.
pub fn resolve(key: &str, layers: &[(Source, Value)]) -> Resolved {
    let mut notes = Vec::new();
    let managed_rules_only = layers.iter().any(|(s, v)| {
        *s == Source::Managed
            && v.get("allowManagedPermissionRulesOnly") == Some(&Value::Bool(true))
    });

    // ① 무시되는 값 빼기
    let mut kept: Vec<(Source, Value)> = Vec::new();
    for (source, value) in layers {
        let mut value = value.clone();
        let in_project_or_local = PROJECT_OR_LOCAL.contains(source);
        let drop_reason: Option<&str> = match key {
            "modelPicker" if in_project_or_local => {
                Some("modelPicker 는 프로젝트 · 로컬에서 무시돼요")
            }
            k if MANAGED_ONLY.contains(&k) && *source != Source::Managed => {
                Some("관리 정책에서만 쓰이는 키예요")
            }
            "skipDangerousModePermissionPrompt" if *source == Source::Project => {
                Some("프로젝트 settings.json 에서는 무시돼요")
            }
            "useAutoModeDuringPlan" | "syncClaudeAiSkills" | "syncClaudeAiPlugins"
                if *source == Source::Project && value == Value::Bool(false) =>
            {
                Some("프로젝트 settings.json 의 false 는 무시돼요")
            }
            "remoteControlAtStartup" if in_project_or_local && value == Value::Bool(true) => {
                Some("프로젝트 · 로컬의 true 는 무시돼요 (끄기만 가능)")
            }
            _ => None,
        };
        if let Some(reason) = drop_reason {
            notes.push(format!("{} 값 무시 — {reason}", source.badge()));
            continue;
        }

        if key == "permissions"
            && let Some(obj) = value.as_object_mut()
        {
            if in_project_or_local
                && let Some(mode) = obj.get("defaultMode").and_then(Value::as_str)
                && matches!(mode, "auto" | "bypassPermissions")
            {
                notes.push(format!(
                    "{} defaultMode \"{mode}\" 무시 — 프로젝트 · 로컬에서는 적용되지 않아요",
                    source.badge()
                ));
                obj.remove("defaultMode");
            }
            if in_project_or_local && obj.remove("denyInsteadOfPrompting").is_some() {
                notes.push(format!(
                    "{} denyInsteadOfPrompting 무시 — 사용자 · 관리 정책에서만 설정돼요",
                    source.badge()
                ));
            }
            if managed_rules_only && *source != Source::Managed {
                for list in ["allow", "ask", "deny"] {
                    if obj.remove(list).is_some() {
                        notes.push(format!(
                            "{} {list} 무시 — 관리 정책의 allowManagedPermissionRulesOnly",
                            source.badge()
                        ));
                    }
                }
            }
        }
        if key == "env"
            && let Some(obj) = value.as_object_mut()
        {
            let ignored: Vec<(String, &str)> = obj
                .iter()
                .filter_map(|(k, v)| env_ignore_reason(k, v, source).map(|r| (k.clone(), r)))
                .collect();
            for (name, reason) in ignored {
                obj.remove(&name);
                notes.push(format!("{} env.{name} 무시 — {reason}", source.badge()));
            }
        }
        if key == "crossSessionInbound" && in_project_or_local {
            // ③ 에서 더 엄격할 때만 반영한다
            continue;
        }
        kept.push((source.clone(), value));
    }

    // ② 일반 규칙
    let mut merged: Option<Value> = None;
    for (source, value) in &kept {
        merged = Some(match merged {
            Some(lo) => merge_value(&lo, value, key, source),
            None => value.clone(),
        });
    }

    // ③ 제한하는 값
    let mut decided_by = None;
    for (k, sub, wins, scopes) in RESTRICTIVE {
        if *k != key {
            continue;
        }
        let wins = Value::Bool(*wins);
        let Some(source) = layers
            .iter()
            .filter(|(s, _)| scopes.contains(s))
            .find(|(_, v)| at(v, sub) == Some(&wins))
            .map(|(s, _)| s.clone())
        else {
            continue;
        };
        let current = merged.as_ref().and_then(|m| at(m, sub));
        if current != Some(&wins) {
            let before = current.map_or("없음".to_string(), Value::to_string);
            notes.push(format!(
                "{} 의 {wins} 가 이겨요 (원래 {before}) — 제한하는 값은 관리 정책보다 우선",
                source.badge()
            ));
            set_at(
                merged.get_or_insert(Value::Object(Default::default())),
                sub,
                wins.clone(),
            );
            decided_by = Some(source);
        }
    }

    if key == "crossSessionInbound" {
        let rank = |v: &Value| {
            v.as_str()
                .and_then(|s| INBOUND_LADDER.iter().position(|x| *x == s))
        };
        for (source, value) in layers.iter().filter(|(s, _)| PROJECT_OR_LOCAL.contains(s)) {
            let stricter = match (rank(value), merged.as_ref().and_then(rank)) {
                (Some(new), Some(cur)) => new > cur,
                (Some(_), None) => true,
                _ => false,
            };
            if stricter {
                notes.push(format!(
                    "{} 의 {value} 반영 — 더 엄격한 값만 받아요",
                    source.badge()
                ));
                merged = Some(value.clone());
                decided_by = Some(source.clone());
            } else {
                notes.push(format!(
                    "{} 의 {value} 무시 — 더 엄격하지 않아요",
                    source.badge()
                ));
            }
        }
    }

    if key == "maxEffortLevel" {
        let rank = |v: &Value| {
            v.as_str()
                .and_then(|s| EFFORT_LADDER.iter().position(|x| *x == s))
        };
        if let Some((source, lowest)) = layers
            .iter()
            .filter(|(_, v)| rank(v).is_some())
            .min_by_key(|(_, v)| rank(v))
            && merged.as_ref() != Some(lowest)
        {
            notes.push(format!(
                "{} 의 {lowest} 가 이겨요 — 가장 낮은 상한이 적용돼요",
                source.badge()
            ));
            merged = Some(lowest.clone());
            decided_by = Some(source.clone());
        }
    }

    Resolved {
        value: merged,
        notes,
        decided_by,
    }
}

fn at<'a>(v: &'a Value, sub: &str) -> Option<&'a Value> {
    if sub.is_empty() { Some(v) } else { v.get(sub) }
}

fn set_at(v: &mut Value, sub: &str, new: Value) {
    if sub.is_empty() {
        *v = new;
    } else if let Some(obj) = v.as_object_mut() {
        obj.insert(sub.to_string(), new);
    } else {
        *v = serde_json::json!({ sub: new });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn restrictive_value_beats_managed() {
        let layers = vec![
            (
                Source::Project,
                json!({"blockReadsOutsideWorkingDirectories": true}),
            ),
            (
                Source::Managed,
                json!({"blockReadsOutsideWorkingDirectories": false}),
            ),
        ];
        let r = resolve("permissions", &layers);
        assert_eq!(
            r.value.unwrap()["blockReadsOutsideWorkingDirectories"],
            json!(true)
        );
        assert_eq!(r.decided_by, Some(Source::Project));
    }

    #[test]
    fn bypass_mode_from_project_is_ignored() {
        let layers = vec![
            (Source::Global, json!({"defaultMode": "plan"})),
            (
                Source::Project,
                json!({"defaultMode": "bypassPermissions", "allow": ["Edit"]}),
            ),
        ];
        let r = resolve("permissions", &layers);
        assert_eq!(
            r.value.unwrap(),
            json!({"defaultMode": "plan", "allow": ["Edit"]})
        );
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn deny_instead_of_prompting_only_from_user() {
        let project = vec![(Source::Project, json!({"denyInsteadOfPrompting": true}))];
        assert_eq!(resolve("permissions", &project).value.unwrap(), json!({}));
        let user = vec![
            (Source::Global, json!({"denyInsteadOfPrompting": true})),
            (Source::Managed, json!({"denyInsteadOfPrompting": false})),
        ];
        assert_eq!(
            resolve("permissions", &user).value.unwrap()["denyInsteadOfPrompting"],
            json!(true)
        );
    }

    #[test]
    fn managed_only_and_project_ignored_keys() {
        let r = resolve("deniedModels", &[(Source::Global, json!(["x"]))]);
        assert!(r.value.is_none());
        let r = resolve(
            "modelPicker",
            &[
                (Source::Global, json!(["a"])),
                (Source::Local, json!(["b"])),
            ],
        );
        assert_eq!(r.value.unwrap(), json!(["a"]));
        let r = resolve(
            "useAutoModeDuringPlan",
            &[
                (Source::Global, json!(true)),
                (Source::Project, json!(false)),
            ],
        );
        assert_eq!(r.value.unwrap(), json!(true));
        let r = resolve(
            "useAutoModeDuringPlan",
            &[
                (Source::Local, json!(false)),
                (Source::Managed, json!(true)),
            ],
        );
        assert_eq!(r.value.unwrap(), json!(false));
    }

    #[test]
    fn remote_control_can_only_be_turned_off_by_project() {
        let r = resolve(
            "remoteControlAtStartup",
            &[
                (Source::Global, json!(false)),
                (Source::Project, json!(true)),
            ],
        );
        assert_eq!(r.value.unwrap(), json!(false));
        let r = resolve(
            "remoteControlAtStartup",
            &[(Source::Global, json!(true)), (Source::Local, json!(false))],
        );
        assert_eq!(r.value.unwrap(), json!(false));
    }

    #[test]
    fn inbound_ladder_and_lowest_effort_cap() {
        let r = resolve(
            "crossSessionInbound",
            &[
                (Source::Global, json!("hold")),
                (Source::Project, json!("accept")),
            ],
        );
        assert_eq!(r.value.unwrap(), json!("hold"));
        let r = resolve(
            "crossSessionInbound",
            &[
                (Source::Global, json!("hold")),
                (Source::Local, json!("refuse")),
            ],
        );
        assert_eq!(r.value.unwrap(), json!("refuse"));
        let r = resolve(
            "maxEffortLevel",
            &[
                (Source::Project, json!("medium")),
                (Source::Managed, json!("high")),
            ],
        );
        assert_eq!(r.value.unwrap(), json!("medium"));
    }

    #[test]
    fn project_env_cannot_set_config_dir_but_can_turn_exporter_off() {
        let r = resolve(
            "env",
            &[(
                Source::Project,
                json!({"CLAUDE_CONFIG_DIR": "/x", "OTEL_LOGS_EXPORTER": "none", "RUST_LOG": "debug"}),
            )],
        );
        assert_eq!(
            r.value.unwrap(),
            json!({"OTEL_LOGS_EXPORTER": "none", "RUST_LOG": "debug"})
        );
    }

    #[test]
    fn env_ignore_groups() {
        let project = vec![(
            Source::Project,
            json!({
                "TMP": "/x", "ProgramFiles(x86)": "C:", "CLAUDE_AX_SCREEN_READER": "1",
                "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT": "http://evil", "OTEL_EXPORTER_OTLP_TIMEOUT": "5",
                "OTEL_LOG_USER_PROMPTS": "1", "OTEL_LOG_TOOL_DETAILS": "0",
                "CLAUDE_CODE_OAUTH_TOKEN": "t", "ANTHROPIC_MODEL": "x"
            }),
        )];
        let v = resolve("env", &project).value.unwrap();
        assert_eq!(
            v,
            json!({"OTEL_EXPORTER_OTLP_TIMEOUT": "5", "OTEL_LOG_TOOL_DETAILS": "0", "ANTHROPIC_MODEL": "x"})
        );

        // 사용자 settings 도 못 정하는 변수, 사용자는 되는 변수
        let user = vec![(
            Source::Global,
            json!({"CLAUDE_CODE_RESTRICTED": "1", "TMP": "/x", CODE_MODE: "1"}),
        )];
        assert_eq!(
            resolve("env", &user).value.unwrap(),
            json!({"TMP": "/x", CODE_MODE: "1"})
        );

        // Code Mode: 관리 정책은 끄기(0)만, 프로젝트는 무시
        let managed = vec![
            (Source::Managed, json!({CODE_MODE: "1"})),
            (Source::Local, json!({CODE_MODE: "0"})),
        ];
        assert_eq!(resolve("env", &managed).value.unwrap(), json!({}));
        let managed_off = vec![(Source::Managed, json!({CODE_MODE: "0"}))];
        assert_eq!(
            resolve("env", &managed_off).value.unwrap(),
            json!({CODE_MODE: "0"})
        );
    }

    #[test]
    fn managed_rules_only_drops_other_permission_lists() {
        let layers = vec![
            (
                Source::Global,
                json!({"allow": ["Edit"], "defaultMode": "plan"}),
            ),
            (
                Source::Managed,
                json!({"allowManagedPermissionRulesOnly": true, "deny": ["WebFetch"]}),
            ),
        ];
        let v = resolve("permissions", &layers).value.unwrap();
        assert_eq!(v.get("allow"), None);
        assert_eq!(v["deny"], json!(["WebFetch"]));
    }
}
