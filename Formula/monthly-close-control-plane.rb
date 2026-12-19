class MonthlyCloseControlPlane < Formula
  desc "Offline monthly close controls and review evidence CLI (close-control)"
  homepage "https://duguid.com.au/tools/monthly-close-controls/"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/monthly-close-control-plane/v1.7.0/monthly-close-control-plane-1.7.0.tar.gz"
  sha256 "3dc7ed0ad5967b1e78276d33aa2cfa3018cf3b71e35d3ee7bbce32de790ce672"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-monthly-close-control-plane-1.7.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "0006fa14e8064ecee3f6e4bdf3628b0fbf2251c659b851c75ae158cd6a03718d"
    sha256 cellar: :any,                 arm64_linux:  "725d1d5e16a41612ce38a94948536499bb722f5bd79dce292e9878ec9d9fb21e"
    sha256 cellar: :any,                 x86_64_linux: "fbe4b3e317454c287274e2fb45ebd8a5929439fc7a1d183c96437f743415e069"
  end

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
