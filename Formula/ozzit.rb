class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/ef97a54c1f979568cf2be02d6c80577bba9d0f56.tar.gz"
  version "3.15.1"
  sha256 "d4b309a59cceb584e96e6db3fb57e26f031824b795175358e2918c576551876d"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.15.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "60ed92acfabfcc42da2644067a25b4d973ca21602bfd77f08240f6978cf1de0b"
    sha256 cellar: :any,                 arm64_linux:  "f8b64265c5af9db46a1d96ef755b210987d7e54bd2465e179e33eb6585995765"
    sha256 cellar: :any,                 x86_64_linux: "5855e00ce8f9520619a656bdcf02b5a6a713676e5b0cbf2958e63d43d114c7c0"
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
