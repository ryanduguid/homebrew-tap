class ReleasePolicy < Formula
  desc "Release and review policy validation and workflow init CLI"
  homepage "https://github.com/ryanduguid/release-policy"
  url "https://github.com/ryanduguid/release-policy/releases/download/v0.12.1/release-policy-0.12.1.tar.gz"
  sha256 "b0a724e047022a379b412f2f64cb07b7c08a549ef82185d2302086197e741328"
  license "Apache-2.0"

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
