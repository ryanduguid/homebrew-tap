class ReviewReadyGate < Formula
  desc "Offline workpaper completeness and tie-out controls CLI (review-ready)"
  homepage "https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/review-ready-gate"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/review-ready-gate/v1.5.0/review-ready-gate-1.5.0.tar.gz"
  sha256 "92b7afad8237456874c4f66153fc62c9297f7aa4ae54759cad7b8aaa35885891"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "NOTICE", "DISCLAIMER.md", "RELEASING.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/review-ready --version")
    # An empty BAS pack must identify the missing trial balance.
    (testpath/"pack").mkpath
    output = shell_output("#{bin}/review-ready gate --profile bas --pack pack --output out", 2)
    assert_match "review-ready: NOT_READY", output
    pack = JSON.parse((testpath/"out/readiness-pack.json").read)
    assert_equal "NOT_READY", pack["overall_status"]
    assert_match(/^MISSING_ARTEFACT,NOT_READY,trial_balance,/, (testpath/"out/findings.csv").read)
  end
end
