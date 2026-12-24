class AusAccountingMcp < Formula
  include Language::Python::Virtualenv

  desc "Local MCP server for Australian accounting reviews and tax worksheets"
  homepage "https://duguid.com.au/tools/australian-tax-ai-agents/"
  url "https://files.pythonhosted.org/packages/c4/46/834db4012bb418b2a159e8ed026f185677416b84f1a3ac9692ab250721d9/aus_accounting_mcp-0.17.2.tar.gz"
  sha256 "4eeb1382076f258c9ea46a7884cde31d919b5436ebbf76d26d4d0da1fe828e25"
  license "AGPL-3.0-or-later"

  depends_on "australian-tax-calculators" => :build
  depends_on "cryptography" => :no_linkage
  depends_on "pydantic" => :no_linkage
  depends_on "python@3.15"
  depends_on "rpds-py" => :no_linkage

  pypi_packages exclude_packages: %w[australian-tax-calculators cryptography pydantic rpds-py]

  resource "anyio" do
    url "https://files.pythonhosted.org/packages/a1/98/7e457a3b014976887a050561955c0b76e1e7e2d6e27b78ecef2ef80518f2/anyio-4.16.0.tar.gz"
    sha256 "59bb03251907983d1603d27c3087ddb1e93299ea2163adcdba37899a4fb12ffb"
  end

  resource "ato-benchmark-compare" do
    url "https://files.pythonhosted.org/packages/92/78/9d3301b3f118e31922f811153da1fe05ed6f5c1b648a03bb7f059239537b/ato_benchmark_compare-0.2.2.tar.gz"
    sha256 "69a5cc5b406c09b33d396fafdcaa3e9bba558cccb478e632816bfe09b8480573"
  end

  resource "attrs" do
    url "https://files.pythonhosted.org/packages/9a/8e/82a0fe20a541c03148528be8cac2408564a6c9a0cc7e9171802bc1d26985/attrs-26.1.0.tar.gz"
    sha256 "d03ceb89cb322a8fd706d4fb91940737b6642aa36998fe130a9bc96c985eff32"
  end

  resource "click" do
    url "https://files.pythonhosted.org/packages/45/37/edbf1b0707709013c0cf2e8317e03d97ed29bf4cac709fe328904ae92a38/click-8.5.1.tar.gz"
    sha256 "9bbfada76703fd1d784b83eea012e3e8c6a001a876543ef104fa56aaaeb072b4"
  end

  resource "div7a-loan-review" do
    url "https://files.pythonhosted.org/packages/e6/68/0b0263abe54f6a54fb1ff3834e41cbaf82db443f21a41505b4a3a900c6a0/div7a_loan_review-0.3.2.tar.gz"
    sha256 "1a2da64e71620e5ca6c0ad874e1c343ceb847025e10c4930ce12df9ae69d7322"
  end

  resource "gst-review" do
    url "https://files.pythonhosted.org/packages/4b/5b/3d75d9b92e023ac0355cf804a8528349f15310a9cd45f7f04b96f84615c5/gst_review-0.1.0.tar.gz"
    sha256 "6524ca3a084300294187a542b6eb42bda59a1c9694d40dcc9a896eeddfb47ab6"
  end

  resource "h11" do
    url "https://files.pythonhosted.org/packages/01/ee/02a2c011bdab74c6fb3c75474d40b3052059d95df7e73351460c8588d963/h11-0.16.0.tar.gz"
    sha256 "4e35b956cf45792e4caa5885e69fba00bdbc6ffafbfa020300e549b208ee5ff1"
  end

  resource "httpcore2" do
    url "https://files.pythonhosted.org/packages/5b/0a/1876043c01e3b70e99f7191e7ee27d7814ce78c53bbd45192fe49b4b1f1d/httpcore2-2.18.1.tar.gz"
    sha256 "102fedc5041ea203b7776445c5a3a41566d8225b030a4bb33cd9c7486645cd5e"
  end

  resource "httpx2" do
    url "https://files.pythonhosted.org/packages/07/34/15ac43ec1628a2528169ae86189ebdfa59bf7987e75fe3060a858f3c0902/httpx2-2.18.1.tar.gz"
    sha256 "f88c9d269efd0b6ee4a8e646a58d2729e91deca8573c99b735de5c9623cb58d6"
  end

  resource "idna" do
    url "https://files.pythonhosted.org/packages/f4/93/83426e4c44739bb1a111a50d9bbb4a6153da9626b0a662a5abf646d95a02/idna-3.22.tar.gz"
    sha256 "136575f565152762663bf6bd8c7f11b78fc2e31c9b7bc2305c5a7bc61b7788ed"
  end

  resource "jsonschema" do
    url "https://files.pythonhosted.org/packages/b3/fc/e067678238fa451312d4c62bf6e6cf5ec56375422aee02f9cb5f909b3047/jsonschema-4.26.0.tar.gz"
    sha256 "0c26707e2efad8aa1bfc5b7ce170f3fccc2e4918ff85989ba9ffa9facb2be326"
  end

  resource "jsonschema-specifications" do
    url "https://files.pythonhosted.org/packages/19/74/a633ee74eb36c44aa6d1095e7cc5569bebf04342ee146178e2d36600708b/jsonschema_specifications-2025.9.1.tar.gz"
    sha256 "b540987f239e745613c7a9176f3edb72b832a4ac465cf02712288397832b5e8d"
  end

  resource "lodgment-calendar" do
    url "https://files.pythonhosted.org/packages/ec/45/19e401b32a2b4bef7a5d1221d18e836b5304fa89749843e31c580eae8ced/lodgment_calendar-0.2.0.tar.gz"
    sha256 "494bd4818701810e893ac34ab7206dbf03d72e9ea1b478ffdb6cf804a73f075e"
  end

  resource "mcp" do
    url "https://files.pythonhosted.org/packages/41/05/35f6937746fb272bafd1b0b2cabf497babadfec71c3e6bbbff812aa387a0/mcp-2.4.0.tar.gz"
    sha256 "d34b032a711ba9228d8e313bdb5d3c47faaeee5e8af0a837e232e6aeb8e126bf"
  end

  resource "mcp-types" do
    url "https://files.pythonhosted.org/packages/f1/25/ece32408c8088058c25293bf89f440b94365a235cff0fd826470eaad782d/mcp_types-2.4.0.tar.gz"
    sha256 "e4894e2cdea74d676929e7a79d18f48651d4d550be9ef2a4f56287493f8aad53"
  end

  resource "opentelemetry-api" do
    url "https://files.pythonhosted.org/packages/ce/34/4c10355ecd42186c1b6585ec1bb8515e7ea2b62aa271664feb60f723e9e1/opentelemetry_api-1.46.2.tar.gz"
    sha256 "8d740299afccbd592fce4e3b37cb48f5f4719ed1ace5415b6e5db9654725ad16"
  end

  resource "payday-super-checker" do
    url "https://files.pythonhosted.org/packages/07/30/2a4a51b7a26fd6e07ec6bb6fa3bf14b1fb9e0e9e25c1e71baef6709f83a3/payday_super_checker-0.2.3.tar.gz"
    sha256 "8e613c5094d4cc8224c63230380ab2c03ef52d52fbcc268f16adb0b1e9322dd5"
  end

  resource "pyjwt" do
    url "https://files.pythonhosted.org/packages/43/ea/5194e52748b0da83d71e082d75496eaec6e58f419f5e184786ded517e6a9/pyjwt-2.15.1.tar.gz"
    sha256 "4f259e80cdfb6b3fc18a7de51fd1ef9ec79652f25019bae68975ca2468a34df8"
  end

  resource "python-multipart" do
    url "https://files.pythonhosted.org/packages/fa/17/7e96d50b03f937bdd5702269da3c680d4fcd483f29d7caa6a38696332743/python_multipart-0.0.37.tar.gz"
    sha256 "fb853e2f2e160cd6139a296c638bb656ab78c5fd37ae07b73e50801b7d936808"
  end

  resource "referencing" do
    url "https://files.pythonhosted.org/packages/22/f5/df4e9027acead3ecc63e50fe1e36aca1523e1719559c499951bb4b53188f/referencing-0.37.0.tar.gz"
    sha256 "44aefc3142c5b842538163acb373e24cce6632bd54bdb01b21ad5863489f50d8"
  end

  resource "sse-starlette" do
    url "https://files.pythonhosted.org/packages/e5/74/65d52700401033bd2a0f230f92d909c66e08057a8adbe910acf5ad77bce0/sse_starlette-4.0.1.tar.gz"
    sha256 "9c17694696fc98f91a5bf2b358c9e2d6c9269e44ad452f4f8feb5c124dcc9e38"
  end

  resource "starlette" do
    url "https://files.pythonhosted.org/packages/91/87/250059077b15ef8892c054aa12a5cf4c7dc9e546c5d91bc07ccfb04c6e56/starlette-1.11.2.tar.gz"
    sha256 "1b1fea89bb142be4c71d5f5570ad4f113a418c5909c5bb351a69a041a4cd89dc"
  end

  resource "truststore" do
    url "https://files.pythonhosted.org/packages/ee/9f/c5201d42a484c061e528825fc8e2d565f5abd50a4ced6fb7d29c4ec99b2b/truststore-0.10.5.tar.gz"
    sha256 "30d36967ccaded5cbb38d602c433f53600036c79d502f4533a49b60a03bbefcd"
  end

  resource "uvicorn" do
    url "https://files.pythonhosted.org/packages/2c/8f/89bff6f7703a2663a234374ee3ae9ec6b99815cb4cfbec2b9f78f781b749/uvicorn-0.58.0.tar.gz"
    sha256 "fa388b2da85283ab6fe2d656cff2c5e067c510b10db907ef71b5903deca4c62f"
  end

  def install
    virtualenv_install_with_resources
    # The server runs only a released calculators executable or one whose SHA-256 is
    # named, so keep a private copy of the brewed one and name that copy's digest.
    calculators = libexec/"australian-tax-calculators"
    cp formula_opt_bin("australian-tax-calculators")/calculators.basename, calculators
    env = { AUS_TAX_CALCULATORS_BIN: calculators, AUS_TAX_CALCULATORS_SHA256: calculators.sha256 }
    bin.children.each do |script|
      script.unlink
      script.write_env_script libexec/"bin"/script.basename, env
    end
  end

  test do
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
