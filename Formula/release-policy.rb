class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.15.2/release-policy-0.15.2.tar.gz"
  sha256 "b7d731193a05e654c3a99ba6e9d266d2f4b2e7017a05072c421f0f84fe108578"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.15.2"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "2d2e689f223fd3c1a7f5877129356005a094627930b6de56d1a8b68fd105ffbf"
    sha256 cellar: :any,                 arm64_linux:  "0b947da0036b06349de749d301d1bf3c7476c42870e662013d144dc244533c9b"
    sha256 cellar: :any,                 x86_64_linux: "b29bde96303075f109492f61980f8f82318629d98d0dee0f30a35a72cd1ebb17"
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
