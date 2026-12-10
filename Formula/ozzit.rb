class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz"
  sha256 "4491c90ee1cf956c2582d85fb070214b7631109e7cdc6714146f774f9f3261c7"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.12.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "0288a3667d74a28c260882794b3a9b49392c714a0e70f2d503694197cb0c9b98"
    sha256 cellar: :any,                 arm64_linux:  "33421bdf232dc815a20585cfc49f0b3c3adaefa4ad4b99bb70a48b13489df1fe"
    sha256 cellar: :any,                 x86_64_linux: "5fc543c65243027d54b0dc9ad72c79b335bcd9330a579a23c58335300a11180a"
  end

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "tools/ozzit")
    pkgshare.install "ozzit.xlsx", "oz.txt", "functions.csv"
    doc.install "README.md", "CHANGELOG.md", "NOTICE", "DISCLAIMER.md"
  end

  def caveats
    <<~EOS
      The Ozzit workbook and formula module were installed to:
        #{opt_pkgshare}/ozzit.xlsx
        #{opt_pkgshare}/oz.txt
        #{opt_pkgshare}/functions.csv

      Ozzit requires Microsoft 365 or Excel 2024 or later.
    EOS
  end

  test do
    output = shell_output("#{bin}/ozzit verify_workbook #{pkgshare}/ozzit.xlsx")
    assert_match "OK:", output
    assert_path_exists pkgshare/"oz.txt"
    assert_path_exists pkgshare/"functions.csv"
  end
end
