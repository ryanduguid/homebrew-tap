class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.16.0/release-policy-0.16.0.tar.gz"
  sha256 "cb3163eda4d4340be25bd6018e06bbb5dc8882ae1221848b7061d07b624da197"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.16.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "21f4ed142befd7c2e4449c1975c4d2e2d052394957fc8e19a55df2aaa691a5ff"
    sha256 cellar: :any,                 arm64_linux:  "ef31f1a6f58155967b605f76fcc3a7f5ab0b2f32d5f0368cf654ce49f4633d1e"
    sha256 cellar: :any,                 x86_64_linux: "a5e4a7a15d7399ce9efd5c2964c4384a051072303a4f637cfe643bba84d1a5ab"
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
