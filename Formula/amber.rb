class Amber < Formula
  desc "Local-first macOS desk app: to-dos, notes, ERDs and AI-written daily reports"
  homepage "https://github.com/JHZLO/amber"
  url "https://github.com/JHZLO/amber/archive/refs/tags/v0.25.10.tar.gz"
  sha256 "ec263d428e8de63638e0410fa2957c1469516756f97a6c299b74345da9183c62"
  license "MIT"
  head "https://github.com/JHZLO/amber.git", branch: "main"

  depends_on "node" => :build
  depends_on "rust" => :build
  depends_on :macos

  def install
    # The repo pins its own rustc through rustup; Homebrew builds with the formula's rust instead.
    system "node", "scripts/build-app.mjs"
    prefix.install "gpui/target/release/bundle/Amber.app"
    (bin/"amber").write <<~SH
      #!/bin/bash
      exec open "#{opt_prefix}/Amber.app" "$@"
    SH
  end

  test do
    assert_path_exists prefix/"Amber.app/Contents/MacOS/amber"
    assert_path_exists bin/"amber"
  end
end
