# claudemgr

Claude Code 설정을 한 화면에서 보고 관리하는 macOS용 터미널 앱(TUI).
전역 · 상위 폴더 · 프로젝트 · 로컬에 흩어진 **CLAUDE.md, settings, 플러그인, 스킬·명령·에이전트, MCP 서버, 훅**을
어디서 왔는지(출처 배지)와 함께 보여 준다.

## 장점

- **출처가 먼저** — 모든 값 옆에 `[G]` 전역 · `[P]` 프로젝트 · `[L]` 로컬 · `[M]` 관리 정책 · `[⊕ 이름]` 플러그인 배지.
- **실제로 적용되는 값** — settings 를 Claude Code 와 같은 규칙으로 합친다. 목록(`permissions.allow` 등)은 범위별로 합치고,
  보안 키 예외와 프로젝트에서 무시되는 값(`bypassPermissions`, 일부 `env` 변수 등)은 `⚑` 로 이유와 함께 표시한다.
- **바꾸기 전엔 항상 보여 주기** — 저장 전 diff, 실행할 명령을 확인 창으로 먼저 보여 주고 `y` 를 눌러야 바뀐다.
- **되돌릴 수 있게** — 고치기 전 `~/.claude/claudemgr/backups/` 에 백업, 삭제는 휴지통으로, `u` 로 마지막 변경 취소.
- **플러그인은 공식 CLI 로** — 설치·켜기·끄기·업데이트·제거는 `claude plugin …` 을 백그라운드로 실행한다.
  받아 둔 마켓 사본에 더 높은 버전이 있으면 `↑` 로 표시하고, `U` 는 마켓을 다시 받은 뒤 그 플러그인을 업데이트한다.

## 설치

```bash
brew tap handpape/tap
brew trust handpape/tap      # 최근 Homebrew 는 외부 tap 을 신뢰해야 설치된다
brew install claudemgr
```

업데이트는 `brew update && brew upgrade claudemgr`. 소스에서 직접 설치하려면 (Rust stable 필요):

```bash
cargo install --git https://github.com/handpape/claudemgr
```

## 실행

```bash
claudemgr              # 현재 폴더 기준
claudemgr ~/dev/myapp  # 다른 프로젝트 기준
claudemgr --version
```

## 탭과 키

| 탭 | 보는 것 | 관리 키 |
|---|---|---|
| 1 개요 | 출처 트리, 개수, CLAUDE.md 로드 순서, 확인할 것 | |
| 2 CLAUDE.md | 로드 체인과 각 파일 본문 | `i` 앱 안 편집 → `ctrl+s` diff 확인 후 저장 · `e` 외부 편집기 |
| 3 Plugins | 설치된 플러그인(새 버전 `↑` 표시) · 마켓플레이스 찾아보기 | `space` 켜기/끄기 · `U` 마켓 받고 업데이트 · `A` 모두 업데이트 · `x` 제거 · `tab` 찾아보기 · `⏎` 설치 |
| 4 Skills·Cmds | 스킬 · 명령 · 에이전트 | `n` 새로 · `c` 복제 · `m` 전역↔프로젝트 · `x` 휴지통 · `s` 필터 |
| 5 MCP | MCP 서버 (env · headers 값은 가림) | |
| 6 Settings | 합친 최종 값과 출처, 훅 | `e` 외부 편집기 |

공통: `1-6` 탭 · `j/k` 이동 · `J/K` 스크롤 · `u` 되돌리기 · `r` 다시 읽기 · `q` 종료

## 릴리스 (관리자)

`Cargo.toml` 의 version 을 올려 커밋한 뒤:

```bash
packaging/release.sh ~/path/to/homebrew-tap
```

태그 push → GitHub Actions 가 Apple Silicon · Intel 실행 파일을 빌드해 릴리스에 올림 → tap 의 `Formula/claudemgr.rb` 갱신.

## 라이선스

MIT
