class AustralianTaxCalculators < Formula
  desc "Deterministic Rust CLI covering 179 bounded Australian tax and super worksheets"
  homepage "https://duguid.com.au/tools/australian-tax-ai-agents/"
  url "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.1/australian-tax-calculators-2.1.1.tar.gz"
  sha256 "5ce4dd40f109ff8dc5f64b679c9c1e03d45be798563b9364983da7bf4f0b9a31"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-australian-tax-calculators-2.1.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "6ddf6e4a2347dcfc6fa9c5ec003eab90536c48a80ec5d372cb8b4065200bbf6c"
    sha256 cellar: :any,                 arm64_linux:  "4313dee1f3250cdb7ec5f8b2ebc22b5bab558bb7947644d6898e1e7a391deb57"
    sha256 cellar: :any,                 x86_64_linux: "c7f5832cf0f275a32f9cf6e4faa228458a6d8fb347abe254bf5fb592bf90263b"
  end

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
