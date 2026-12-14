class TaxRadarAu < Formula
  desc "Commonwealth tax legislation corpus builder and change-review queue CLIs"
  homepage "https://github.com/ryanduguid/PaulGoodman"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/v0.13.0/au-tax-legislation-corpus-builder-0.13.0.tar.gz"
  sha256 "7d8807f006dc36bbe9be1ae3d6641e5b3491dd5e74c009aa4b44273d44625d76"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-tax-radar-au-0.13.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "14f09a710dd283c381300b17a9954287860523a363898accf37c7820bea52402"
    sha256 cellar: :any,                 arm64_linux:  "e78bfdd11b45811f34c3c1785721b448657c55aa38fa15737f47af303f46b2e6"
    sha256 cellar: :any,                 x86_64_linux: "461dc2644b1f68a96f5e5c0cbdf3add3270161fd9a058e4bd271f8a8c98cc96c"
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
