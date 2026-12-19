class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/5add0ca7e28515ef0dfb67a2711e24ce273baa49.tar.gz"
  version "3.16.0"
  sha256 "8d3bfdb390f5052101bacce284d926c16cee1c1de11a99b4c9c0e226f2736e79"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.16.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "4cd601cdff603c27f5474390993fe9077f94238833fcfe5f4ea9770fd41cf9b8"
    sha256 cellar: :any,                 arm64_linux:  "f7a08fd1ff83082a0dc114d016603ccb4d54b3b8b15f91debb8ccffa10f6be51"
    sha256 cellar: :any,                 x86_64_linux: "a17ceff5129c2722997da5f314811fbcafcb84c083b821e1ea1fa8886439d7c2"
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
