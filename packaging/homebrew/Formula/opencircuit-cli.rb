class OpencircuitCli < Formula
  desc "OpenCircuit CLI, nonlinear MNA simulator, 13-format exporter & 26-tool MCP server"
  homepage "https://opencircuit.beneb.systems/"
  version "0.10.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-macos-arm64.tar.gz"
      sha256 "29de8b1027edc52963656c27040622ea304969568c3ee4fac72ea334ec495af1"
    else
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-macos-x64.tar.gz"
      sha256 "6f2bbdd675a00255f2dff5378002e28547b17cfe467d292cf491280e0bc84d02"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-linux-arm64.tar.gz"
      sha256 "1ddf2372cab7bcfb9bedee44040066ffc757d2fe6d51e985d0d51eb04b2f980a"
    else
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-linux-x64.tar.gz"
      sha256 "1269c77451c0b9f348a5ef317cf8a392d0f49ef7eef385e8aff60b8997b91d9e"
    end
  end

  def install
    bin.install "opencircuit-engine", "opencircuit-server", "opencircuit-desktop"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/opencircuit-engine --version")
  end
end
