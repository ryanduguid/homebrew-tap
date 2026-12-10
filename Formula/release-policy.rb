class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.11.0/release-policy-0.11.0.tar.gz"
  sha256 "74d13c97fa8554133d0a0060db28c4d1e4e18721abba8c55771c5b8d69d0eb87"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.11.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "e583968015dd289394719948ad0ee71e4fa8d6e58b7eed4b3e52cbaa2bbb9dfc"
    sha256 cellar: :any,                 arm64_linux:  "3c98cfb924fcf64fb7e4aa232b635c36b04d7378b4187a75629f7b22b4233561"
    sha256 cellar: :any,                 x86_64_linux: "c48e3b20407613ec414724ec55cf30e7d2cd87d7c810de1b74fcb432f5aa3c9a"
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
