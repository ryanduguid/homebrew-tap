class ReviewReadyGate < Formula
  desc "Offline workpaper completeness and tie-out controls CLI (review-ready)"
  homepage "https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/review-ready-gate"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/review-ready-gate/v1.3.1/review-ready-gate-1.3.1.tar.gz"
  sha256 "0f2a74ca814d3a70d797e583872dad1242cd69842ca9f5a8eac9d395a252892e"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-review-ready-gate-1.3.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "7f6dafc46b8209694a0feabdc71f598d7edc5212ab2dd59b5bbc9dd697287030"
    sha256 cellar: :any,                 arm64_linux:  "69100db1143f469404779573e7e0b0c2923418bfb3ca7c8ffc4375dd914d74c6"
    sha256 cellar: :any,                 x86_64_linux: "0c94ac4c1d91ac535f4f76c0c639f6641dca4b08ddd650fe45ea7721cb7e9da7"
  end

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "NOTICE", "DISCLAIMER.md", "RELEASING.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/review-ready --version")
    # An empty BAS pack is refused with findings, not passed.
    (testpath/"pack").mkpath
    output = shell_output("#{bin}/review-ready gate --profile bas --pack pack --output out", 2)
    assert_match "review-ready: NOT_READY", output
    assert_path_exists testpath/"out/readiness-pack.json"
    assert_path_exists testpath/"out/findings.csv"
  end
end
