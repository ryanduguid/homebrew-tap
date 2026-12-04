class Ozzit < Formula
  desc "Native Microsoft Excel LAMBDA functions for Australian financial modelling"
  homepage "https://duguid.com.au/tools/ozzit/"
  url "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.11.0.tar.gz"
  sha256 "6236441a84c43395932c701aba88c293e4017265ffbbedc2fba05bbb85ba9944"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-ozzit-3.11.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "9d7baa571f4ad162fb6286fda809f2ca65aab171ac0b908d4982a06129afd1b2"
    sha256 cellar: :any,                 arm64_linux:  "0729f06e914740ab8558112a7f65d8ff0782489cdc26040a1c0d4a217d72f797"
    sha256 cellar: :any,                 x86_64_linux: "61d90ceffc7bd3e3669e0f1b2a408f97c6ca7a40f682c196cc1aad799c9db2c6"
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
