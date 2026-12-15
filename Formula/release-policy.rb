class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.15.0/release-policy-0.15.0.tar.gz"
  sha256 "b02c4624c7561a433c8d87dc8e04223c6ae9addb3fa47e3955194995afc94cb5"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.15.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "af0134f9a870cb66f000718a946b31031ef6dc01c5fa452c768936d934170f02"
    sha256 cellar: :any,                 arm64_linux:  "421e090240ece96f8a27eb9c5f2a385f76acc4217729e3cf334ba9925b5a5f70"
    sha256 cellar: :any,                 x86_64_linux: "9e883cd3665b41087500080f84919832c70e1c96a52fd84c0e732000cbb2d14b"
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
