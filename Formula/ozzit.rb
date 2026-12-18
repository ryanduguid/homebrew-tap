class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/be8c8e3b5bc54c67e3ae3142ad3dc267f6edeca7.tar.gz"
  version "3.14.0"
  sha256 "0ed1d7bfb6d48a31675b07b78e666d721e2a0044aff5f0d67d2f21d74e66f6aa"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.14.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "08ff0960a52803a732f3cade3aca7251c76674dcffc9cb2ccb4f382aa2a1251c"
    sha256 cellar: :any,                 arm64_linux:  "4dac9900c09985d6d18fc26a764215e8e77e9fdf42d6f6e7649314d0b75dde91"
    sha256 cellar: :any,                 x86_64_linux: "2394170e8d236b4a72b8021021af97a44220ab578136cdfde28d6ea5b57963f3"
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
