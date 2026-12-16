class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.15.1/release-policy-0.15.1.tar.gz"
  sha256 "a669138cb7d737941f6489fb4860fa078c7cb2fc07b59cdf85779371fe89854c"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.15.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "269676d80a97d0bfbaa912f9ce1b9315b665181d3b33821a8b1042dc38af3a14"
    sha256 cellar: :any,                 arm64_linux:  "a071526d2033e70cc09a34dc51679355988dbec47e8af71ce70c41ff23520525"
    sha256 cellar: :any,                 x86_64_linux: "f7a16025fcbdd3c138d76a7952856372b29208ff8b0e0f71842bfd67551e91bb"
  end

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args, "--bin", "release-policy"
    doc.install "README.md", "NOTICE", "LICENSE"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/release-policy --version")
    system "git", "init", "--quiet"
    (testpath/"VERSION").write "1.0.0\n"
    (testpath/".github/workflows/ci.yml").write <<~YAML
      name: ci
      on: push
      jobs:
        test:
          runs-on: ubuntu-latest
          steps:
            - run: "true"
    YAML
    args = %w[init --family archive --artifact-stem demo]
    system bin/"release-policy", *args, "--required-check", ".github/workflows/ci.yml: test"
    workflow = (testpath/".github/workflows/release.yml").read
    assert_match %r{uses: ryanduguid/release-policy/\.github/workflows/release-archive\.yml@\h{40}}, workflow
    assert_match ".github/workflows/ci.yml: test", workflow
  end
end
