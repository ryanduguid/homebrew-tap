class TheExchequerTally < Formula
  desc "Corporate tax, franking ledger and Division 203 review CLI"
  homepage "https://duguid.com.au/tools/company-tax-franking/"
  url "https://github.com/ryanduguid/australian-accounting/releases/download/the-exchequer-tally/v1.0.0/the-exchequer-tally-1.0.0.tar.gz"
  sha256 "b99995c3da5a48ac0b482d5ee4eff3aa089ccccf287a8435e060278e711b28a1"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-the-exchequer-tally-1.0.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "c476209f2877dcf8c3b9f8b6eb12478704048a5a60dd3a07708056a2bdf241d6"
    sha256 cellar: :any,                 arm64_linux:  "4ef6843d48d5a37ba2c15fc6afb7fc952c50d0b14573be81bd34ffc62b45bc76"
    sha256 cellar: :any,                 x86_64_linux: "9dbcda5323981b4ab5d9bff40dbe011299e347cc49b0f20d0ddf14e782b6dd2a"
  end

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "CHANGELOG.md", "NOTICE", "DISCLAIMER.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/the-exchequer-tally --version")
    facts = {
      financial_year:      2027,
      aggregated_turnover: "1000000",
      assessable_income:   "500000",
      passive_income:      "100000",
    }.to_json
    result = JSON.parse(pipe_output("#{bin}/the-exchequer-tally corporate-tax", facts, 0))
    assert_equal "0.250", result["applicable_rate"]
    assert result["is_base_rate_entity"]
  end
end
