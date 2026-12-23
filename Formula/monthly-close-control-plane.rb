class MonthlyCloseControlPlane < Formula
  desc "Offline monthly close controls and review evidence CLI (close-control)"
  homepage "https://duguid.com.au/tools/monthly-close-controls/"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/monthly-close-control-plane/v1.8.1/monthly-close-control-plane-1.8.1.tar.gz"
  sha256 "b15e766e4866009967044c798b98c69b0dbc07c24fafd8a8d6f0ecbc01aced39"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "NOTICE", "DISCLAIMER.md", "RELEASING.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/close-control --version")
    # The demo writes fabricated inputs and reviews them; exit 2 means exceptions to review.
    assert_match "close-control: REVIEW", shell_output("#{bin}/close-control demo --output demo", 2)
    assert_path_exists testpath/"demo/pack/close-review-pack.json"
    assert_path_exists testpath/"demo/pack/exceptions.csv"
  end
end
