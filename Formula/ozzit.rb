class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.10.0.tar.gz"
  sha256 "be898e8cfc76090abb6d80b9f46aa0a50b1fcfff87df0a34eeb3a703d9a0512b"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.10.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "bb4ec8a72b1cfc1ec67b497174fee7ba5c8cdc731421c753cb74d801a2fcb2c9"
    sha256 cellar: :any,                 arm64_linux:  "267edaeb6f7c0c0d224f63d639f8cebaba50926cbdd6c4d6d6cd8f0279acd6ab"
    sha256 cellar: :any,                 x86_64_linux: "96e7ad1d162d91e915f89945ce0f2d8d1213326ff094a04c05633c452ff09bd4"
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
