class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.13.0/release-policy-0.13.0.tar.gz"
  sha256 "da8957e723fc0b85e087b477e42ded560eeba7140181550a74ab28bb444f6207"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-release-policy-0.13.0"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "abbcd6ec653277f765659482bbf4fa5db0ee665e98b0e06e7453135d5e7da97b"
    sha256 cellar: :any,                 arm64_linux:  "0984d5c02cc27650405521f81ab159260c9e726a08305553fa45ed5afd5a9060"
    sha256 cellar: :any,                 x86_64_linux: "3345401deec5c923895c453988e7287c7a6af141c1a484dc67baec56e9bc7c18"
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
