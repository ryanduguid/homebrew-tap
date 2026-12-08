class TaxRadarAu < Formula
  desc "Commonwealth tax legislation corpus builder and change-review queue CLIs"
  homepage "https://github.com/ryanduguid/PaulGoodman"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/v0.12.0/au-tax-legislation-corpus-builder-0.12.0.tar.gz"
  sha256 "858b87b856a73714831835bd9d789bad871633c6af993954b138d5f03c48d5ec"
  license "Apache-2.0"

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
