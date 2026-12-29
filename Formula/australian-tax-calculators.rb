class AustralianTaxCalculators < Formula
  desc "Deterministic Rust CLI covering 181 bounded Australian tax and super worksheets"
  homepage "https://duguid.com.au/tools/australian-tax-ai-agents/"
  url "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.3.8/australian-tax-calculators-2.3.8.tar.gz"
  sha256 "7a06382e8b4ad54a075b6a61f94b6d919cb142a9bd2dcc6cc8e393ec19f97dee"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "CHANGELOG.md", "NOTICE", "DISCLAIMER.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/australian-tax-calculators --version")
    facts = { scope_confirmed: true, year: "2025-26", amount: "1100", gst_inclusive: true }.to_json
    result = JSON.parse(pipe_output("#{bin}/australian-tax-calculators gst", facts, 0))
    assert_equal "100.00", result.dig("amounts", "gst")
  end
end
