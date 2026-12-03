class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.9.0.tar.gz"
  sha256 "994d6a1aa06a8b5e85942ef3fce255d37eccd9c8d241150231779c5ad1a4a675"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.9.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "bfdf69ac297a2b3c757ef92a7c845389242e3c7620bca7c12c3e788c67e1fcef"
    sha256 cellar: :any,                 arm64_linux:  "ccca7786ae55f6789e096a9e12027aba3a5988d8f1b4357a1e6c5953bdc79450"
    sha256 cellar: :any,                 x86_64_linux: "3454952e731dded1e821dad72ce5650a8dc55147a0f094b1b90c26ab254d74bd"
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
