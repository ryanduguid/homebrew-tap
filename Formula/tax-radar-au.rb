class TaxRadarAu < Formula
  desc "Commonwealth tax legislation corpus builder and change-review queue CLIs"
  homepage "https://github.com/ryanduguid/PaulGoodman"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/v0.11.0/au-tax-legislation-corpus-builder-0.11.0.tar.gz"
  sha256 "66bd8706ec87769b060cfd6e415638c23af8c5dbe304149e4f0642d1cef3c02a"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-tax-radar-au-0.11.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "4bd331e6bba440e4d13a84a59a2f8eaf38cf9ec41d29c30076c153bda9482d64"
    sha256 cellar: :any,                 arm64_linux:  "f5663070d40684a38ef91db2411a9b7a15caa8d4bdc929a2f2bba510b6b3ec16"
    sha256 cellar: :any,                 x86_64_linux: "5f5a90e71a74ad52b385cafb24ca9575d39b43ddf770b0241e18d37532f657ea"
  end

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    pkgshare.install "samples/search-demo"
    doc.install "README.md", "NOTICE", "LICENSE"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/tax-radar-au --version")
    assert_match version.to_s, shell_output("#{bin}/fadden --version")
    # Index the fabricated Sample Consumption Tax Act 2099, then check a draft that cites it.
    demo = pkgshare/"search-demo"
    output = shell_output("#{bin}/fadden search build #{demo} --out #{testpath}/demo.sqlite")
    assert_match "indexed 1 titles", output
    # The sample draft cites one section the index does not hold, so the check exits 1.
    checked = shell_output("#{bin}/fadden search cite-check #{testpath}/demo.sqlite #{demo}/draft.md", 1)
    assert_match "2 citations: 1 resolved, 1 not_held", checked
  end
end
