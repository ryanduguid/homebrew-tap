class MonthlyCloseControlPlane < Formula
  desc "Offline monthly close controls and review evidence CLI (close-control)"
  homepage "https://duguid.com.au/tools/monthly-close-controls/"
  url "https://github.com/ryanduguid/accounting-review-pipeline/releases/download/monthly-close-control-plane/v1.5.1/monthly-close-control-plane-1.5.1.tar.gz"
  sha256 "1717e22a09a8ad4d1b55f271e62253b46996bd441bbf8fdfd2dd3cef41c3b624"
  license "AGPL-3.0-or-later"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-monthly-close-control-plane-1.5.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "ec635435b82d1603e54c2142b51f9fcdef7108b149a4434b2e4001a242e98fc9"
    sha256 cellar: :any,                 arm64_linux:  "b7bb8797e341fe381415387a545fcc81ba0adf92961a014fe5c93625ea392042"
    sha256 cellar: :any,                 x86_64_linux: "32bda7144afa3361acdd585797ed6bb888f07e18fe74e4f1eb94473b6ad4cd8b"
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
