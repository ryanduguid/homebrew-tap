class TaxRadarAu < Formula
  desc "Commonwealth tax legislation corpus builder and change-review queue CLIs"
  homepage "https://github.com/ryanduguid/PaulGoodman"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/v0.14.0/au-tax-legislation-corpus-builder-0.14.0.tar.gz"
  sha256 "e6d4c9fdf91b753d38c9efd9ccabbf0aa5a57a39d5fc30ae5ede9b0de0d1099b"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-tax-radar-au-0.14.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "79b9cfe30742f8eb1e4c76c59001be27831a86567bf86ebbc73062c6e1c6d6b4"
    sha256 cellar: :any,                 arm64_linux:  "f25b216315bb3bbec67a93717fc1fea4a5cfa1a37d4286091edbc48927b13461"
    sha256 cellar: :any,                 x86_64_linux: "026ef707b12b927e37b8f7f7fcf33fa9028f5d515b9d418811bfd75305ce6122"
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
