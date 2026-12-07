class ReviewReadyGate < Formula
  desc "Offline workpaper completeness and tie-out controls CLI (review-ready)"
  homepage "https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/review-ready-gate"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/review-ready-gate/v1.2.1/review-ready-gate-1.2.1.tar.gz"
  sha256 "8b7c9aef9e1108a8df3f7e485f1fad8cac9429a34246a98a7bd6a1e72378d301"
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
