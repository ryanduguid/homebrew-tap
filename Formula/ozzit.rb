class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/3f676f9a2fca1c408e16833478dc7d188ce4fbc9.tar.gz"
  version "3.13.0"
  sha256 "593e76e8d664a927d58baffc18c17730bf7ead4229f19c25916dda9b10c20a7f"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.13.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "b32f1a8f0a4baca73395a09f2a5b0fa0c3d1e7f68449969c0ba848649ceef8b2"
    sha256 cellar: :any,                 arm64_linux:  "45f75a30e92a29d08f21bea77ff86252d1c70aa0357791e20c1bc5c2f46b6885"
    sha256 cellar: :any,                 x86_64_linux: "caa51051d7337a5e98d5caf4fdb05f6b1a6582e3c0e45f56342fb819e5777526"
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
