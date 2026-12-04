# handpape/homebrew-tap 의 Formula/claudemgr.rb 원본 (템플릿).
# __VERSION__ / __ARM_SHA256__ / __INTEL_SHA256__ 은 packaging/release.sh 가 채운다.
# 미리 빌드한 실행 파일(GitHub 릴리스, .github/workflows/release.yml)을 받으므로 Rust 빌드가 없다.
class Claudemgr < Formula
  desc "Terminal app to view and manage Claude Code settings, plugins, skills and MCP"
  homepage "https://github.com/handpape/claudemgr"
  version "__VERSION__"
  license "MIT"

  on_arm do
    url "https://github.com/handpape/claudemgr/releases/download/v__VERSION__/claudemgr-v__VERSION__-aarch64-apple-darwin.tar.gz"
    sha256 "__ARM_SHA256__"
  end
  on_intel do
    url "https://github.com/handpape/claudemgr/releases/download/v__VERSION__/claudemgr-v__VERSION__-x86_64-apple-darwin.tar.gz"
    sha256 "__INTEL_SHA256__"
  end

  depends_on :macos

  def install
    bin.install "claudemgr"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/claudemgr --version")
    assert_match "claudemgr", shell_output("#{bin}/claudemgr --help")
  end
end
