class MonthlyCloseControlPlane < Formula
  desc "Offline monthly close controls and review evidence CLI (close-control)"
  homepage "https://duguid.com.au/tools/monthly-close-controls/"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/monthly-close-control-plane/v1.6.1/monthly-close-control-plane-1.6.1.tar.gz"
  sha256 "06da25b54d65271ecced4f09e219873d63b74afaef6547e5014ce42d65b8e644"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-monthly-close-control-plane-1.6.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "476f7d46c1e67ae2879d82befd21ee70722ce07db13bb0b15f9d545afcdc3d5b"
    sha256 cellar: :any,                 arm64_linux:  "4100b106c3c67d0845b5ce03cdd391dbff65c3714d9166887f6716e60a852c04"
    sha256 cellar: :any,                 x86_64_linux: "10d42115b3ce8403178adabe68a4d32d4ddbd47b382d9f01c1ac3fb3c85d75e3"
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
