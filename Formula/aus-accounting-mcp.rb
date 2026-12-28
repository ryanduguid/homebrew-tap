class AusAccountingMcp < Formula
  desc "Local MCP server for Australian accounting reviews and tax worksheets"
  homepage "https://duguid.com.au/tools/australian-tax-ai-agents/"
  url "https://github.com/ryanduguid/australian-accounting/archive/d90732fe5ef8ba2efe060f146f354e9d0c16957a.tar.gz"
  version "1.0.2"
  sha256 "730be4fe7119540265acbd7a10c15dd4bddd4ea5e47e2f1e4f1dd29faec76fd3"
  license "AGPL-3.0-or-later"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "apps/aus-accounting-mcp"), "--bin", "aus-accounting-mcp"
    doc.install "apps/aus-accounting-mcp/README.md",
                "apps/aus-accounting-mcp/NOTICE",
                "apps/aus-accounting-mcp/DISCLAIMER.md",
                "apps/aus-accounting-mcp/NATIVE.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/aus-accounting-mcp --version")
    start = {
      jsonrpc: "2.0",
      id:      1,
      method:  "initialize",
      params:  {
        protocolVersion: "2025-06-18",
        capabilities:    {},
        clientInfo:      { name: "brew-test", version: "1" },
      },
    }
    facts = { kind: "gst", year: "2025-26", scope_confirmed: true, amount: "1100", gst_inclusive: true }
    worksheet = {
      jsonrpc: "2.0",
      id:      2,
      method:  "tools/call",
      params:  { name: "calculate_tax_worksheet", arguments: { facts: } },
    }
    messages = [start, { jsonrpc: "2.0", method: "notifications/initialized" }, worksheet]
    # Wait for each reply before the next request: the server drops a call still
    # running when its input closes.
    started, calculated = IO.popen((bin/"aus-accounting-mcp").to_s, "r+") do |server|
      messages.filter_map do |message|
        server.puts message.to_json
        server.flush
        next unless message[:id]

        loop do
          reply = JSON.parse(server.gets)
          break reply if reply["id"] == message[:id]
        end
      end
    end
    assert_equal version.to_s, started.dig("result", "serverInfo", "version")
    assert_equal "100.00", calculated.dig("result", "structuredContent", "amounts", "gst"), calculated.to_json
  end
end
