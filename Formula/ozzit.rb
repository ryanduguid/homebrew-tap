class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/865f563fc53325780e1db6bdd44739fb25aab217.tar.gz"
  version "3.17.0"
  sha256 "eb60202c8b2c45dbd6dffc97b961ae5f480eba3a6064b8d6a2b433462c945f70"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.17.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "681fe0dffc632040b46e0c475a3935f8d04412322897a5124fb62f82d67dd6ec"
    sha256 cellar: :any,                 arm64_linux:  "d930e42171334f6b47c9483c9031d081315625447d0795a6384b34f169e78b85"
    sha256 cellar: :any,                 x86_64_linux: "1e18a7dece98eabf6373cfeec7f7a424f1ca853e969de84531640e42b10f990d"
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
