class SolomonsSword < Formula
  desc "Deterministic Division 6 trust allocation, s 100A and s 99B review CLI"
  homepage "https://duguid.com.au/tools/trust-distributions/"
  url "https://github.com/ryanduguid/australian-accounting/releases/download/solomons-sword/v1.1.1/solomons-sword-1.1.1.tar.gz"
  sha256 "9056ff126c52abf7dcf9bef7edf5b85dacda43a15c1f17cede97d2ff8619de32"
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
