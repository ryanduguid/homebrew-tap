class SolomonsSword < Formula
  desc "Deterministic Division 6 trust allocation, s 100A and s 99B review CLI"
  homepage "https://duguid.com.au/tools/trust-distributions/"
  url "https://github.com/ryanduguid/australian-accounting/releases/download/solomons-sword/v1.0.0/solomons-sword-1.0.0.tar.gz"
  sha256 "498429463db5cac6bd05dfdfba5a6952937b2bc7fc1bb1a8a46147c57a8c1bd9"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "CHANGELOG.md", "NOTICE", "DISCLAIMER.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/solomons-sword --version")
    facts = {
      financial_year:    2025,
      assessable_income: "1000",
      deductions:        "0",
      partners:          [
        { name: "A", residency: "resident", interest_percentage: "50" },
        { name: "B", residency: "resident", interest_percentage: "50" },
      ],
    }.to_json
    result = JSON.parse(pipe_output("#{bin}/solomons-sword partnership-net-income", facts, 0))
    assert_equal "1000.00", result["net_income"]
    assert_equal %w[500.00 500.00], result["partners"].map { |partner| partner["assessable_income"] }
  end
end
