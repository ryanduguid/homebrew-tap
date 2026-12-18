class TaxRadarAu < Formula
  desc "Commonwealth tax legislation corpus builder and change-review queue CLIs"
  homepage "https://github.com/ryanduguid/PaulGoodman"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/v0.15.0/au-tax-legislation-corpus-builder-0.15.0.tar.gz"
  sha256 "888b8ec5ad88804742719b3701bc4dc43d1ba54148302a4819f6c6964da5a947"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-tax-radar-au-0.15.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "e44b288e9bd12de47d1c78b710381e4f96bdc10380d2e01b153f21821c9f74ec"
    sha256 cellar: :any,                 arm64_linux:  "c45612869c6a3f719b5fc215b65150331c1a0dba85e55b406a4e084aa5cb1344"
    sha256 cellar: :any,                 x86_64_linux: "0d170441d7633a6a5a2bd66096c2af960289228d041e338a61f53b9acedbb145"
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
