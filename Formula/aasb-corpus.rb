require "digest"

class AasbCorpus < Formula
  desc "Offline SQLite FTS5 index CLI for local AASB standards PDFs"
  homepage "https://github.com/ryanduguid/aasb-corpus"
  url "https://github.com/ryanduguid/aasb-corpus/releases/download/v0.2.1/aasb-corpus-0.2.1.tar.gz"
  sha256 "835c3000a9fbd3369096f2c40fe68014bb4984da582be0c6352af80e8ab305e3"
  license "Apache-2.0"

  bottle do
    root_url "https://github.com/ryanduguid/homebrew-tap/releases/download/bottles-aasb-corpus-0.2.1"
    sha256 cellar: :any_skip_relocation, arm64_tahoe:  "558c65b6fcd90639e8867b4aa397760c6916baa499dc1317285ce04fc3b96461"
    sha256 cellar: :any,                 arm64_linux:  "59bcc7f9b19694e545fcec95b88c42ffcc25a2db5907719c9ae38777b306947b"
    sha256 cellar: :any,                 x86_64_linux: "e9791f5ff414993329b9314316c01d2a0da1342e676b27d631fb5f3ac59fcd65"
  end

  depends_on "rust" => :build

  on_linux do
    depends_on "pkgconf" => :build
    depends_on "openssl@4"
  end

  def install
    if OS.linux?
      ENV["OPENSSL_DIR"] = formula_opt_prefix("openssl@4")
      ENV["OPENSSL_NO_VENDOR"] = "1"
    end
    system "cargo", "install", *std_cargo_args
    doc.install "README.md", "NOTICE", "LICENSE"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/aasb-corpus --version")

    root = testpath/"snapshot"
    (root/"source").mkpath
    source = "Fabricated source bytes for an offline index check"
    sha = Digest::SHA256.hexdigest(source)
    (root/"source/sample.pdf").write source
    source_manifest = {
      files: [
        {
          filename:   "sample.pdf",
          source_url: "https://example.invalid/sample.pdf",
          sha256:     sha,
          page_count: 1,
        },
      ],
    }
    (root/"source/manifest.json").write source_manifest.to_json

    extracted = root/"extracted"/sha
    extracted.mkpath
    page_row = {
      page:         1,
      text:         "A fabricated lease liability",
      provenance:   "native",
      needs_review: false,
    }
    page = "#{page_row.to_json}\n"
    (extracted/"pages.jsonl").write page
    extraction_manifest = {
      source_manifest_sha256: Digest::SHA256.file(root/"source/manifest.json").hexdigest,
      documents:              [
        {
          sha256:       sha,
          page_count:   1,
          pages_sha256: Digest::SHA256.hexdigest(page),
        },
      ],
      failures:               [],
    }
    (root/"extracted/manifest.json").write extraction_manifest.to_json
    (root/"catalogue.json").write({ versions: [], amendments: [] }.to_json)

    built = JSON.parse(shell_output("#{bin}/aasb-corpus build #{root}"))
    assert_equal 1, built["pages"]
    verified = JSON.parse(shell_output("#{bin}/aasb-corpus verify #{root}"))
    assert_equal true, verified["verified"]
    hits = JSON.parse(shell_output("#{bin}/aasb-corpus search #{root} lease"))
    assert_equal 1, hits["results"].length
    assert_equal 1, hits["results"][0]["pdf_page"]
  end
end
