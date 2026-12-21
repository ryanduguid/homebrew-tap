class ReviewReadyGate < Formula
  desc "Offline workpaper completeness and tie-out controls CLI (review-ready)"
  homepage "https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/review-ready-gate"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/review-ready-gate/v1.4.0/review-ready-gate-1.4.0.tar.gz"
  sha256 "8948fbf2b107c81564a1b8fcddb73c46a491f19c8d02f7db52f6ec67d9a618db"
  license "AGPL-3.0-or-later"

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
