require "digest"

class AasbCorpus < Formula
  desc "Offline SQLite FTS5 index CLI for local AASB standards PDFs"
  homepage "https://github.com/ryanduguid/PaulGoodman/tree/main/aasb-corpus"
  url "https://github.com/ryanduguid/PaulGoodman/releases/download/aasb-corpus/v0.5.1/aasb-corpus-0.5.1.tar.gz"
  sha256 "ded891315be56230e723f63d35cf0070c3a19a93f5e7b209e9f1fefc9ed27043"
  license "Apache-2.0"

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
