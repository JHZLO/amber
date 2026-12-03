class Amber < Formula
  desc "Local-first macOS desk app: to-dos, notes, ERDs and AI-written daily reports"
  homepage "https://github.com/JHZLO/amber"
  url "https://github.com/JHZLO/amber/archive/refs/tags/v0.25.7.tar.gz"
  sha256 "082854e5c2b6ccab760d89c53366ba19868a88633bcab0a8b68ee0060547b443"
  license "MIT"
  head "https://github.com/JHZLO/amber.git", branch: "main"

  depends_on "node" => :build
  depends_on "rust" => :build
  depends_on :macos

  def install
    # The repo pins its own rustc through rustup; Homebrew builds with the formula's rust instead.
    system "node", "scripts/build-app.mjs"
    prefix.install "gpui/target/release/bundle/Amber.app"
  end

  def caveats
    <<~EOS
      Amber.app was installed to:
        #{opt_prefix}/Amber.app
      Copy it to Applications to open it from Spotlight or Launchpad:
        ditto #{opt_prefix}/Amber.app /Applications/Amber.app
    EOS
  end

  test do
    assert_path_exists prefix/"Amber.app/Contents/MacOS/amber"
  end
end
