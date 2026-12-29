class MonthlyCloseControlPlane < Formula
  desc "Offline monthly close controls and review evidence CLI (close-control)"
  homepage "https://duguid.com.au/tools/monthly-close-controls/"
  url "https://github.com/ryanduguid/MonthEndgame/releases/download/monthly-close-control-plane/v2.2.0/monthly-close-control-plane-2.2.0.tar.gz"
  sha256 "a05de179b636ddaaf5924457e5acf348d7b70a6b04ca3d7e0023dff4234db8fc"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "NOTICE", "DISCLAIMER.md", "RELEASING.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/close-control --version")
    # The demo compares June and July across the financial year boundary.
    assert_match "close-control: REVIEW", shell_output("#{bin}/close-control demo --output demo", 2)
    pack = JSON.parse((testpath/"demo/pack/close-review-pack.json").read)
    assert_equal "REVIEW", pack["overall_status"]
    assert_match(/^financial_year_reset,REVIEW,/, (testpath/"demo/pack/exceptions.csv").read)
  end
end
