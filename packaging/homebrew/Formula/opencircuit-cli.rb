class OpencircuitCli < Formula
  desc "OpenCircuit CLI, nonlinear MNA simulator, 13-format exporter & 26-tool MCP server"
  homepage "https://opencircuit.beneb.systems/"
  version "0.11.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-macos-arm64.tar.gz"
      sha256 "86fbd9d5432caaf2b56a6e8c383dbf47a06978c3a40ce2aa045e61731f2751a4"
    else
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-macos-x64.tar.gz"
      sha256 "76f3d9fb01b4022e70480b9816f5565f10cb929b8a1005427b6b051256654964"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-linux-arm64.tar.gz"
      sha256 "aa30170ef69ae65560551c1d3db3ee199b6d3823641b1bb9c7033d51d9e7a19f"
    else
      url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-linux-x64.tar.gz"
      sha256 "e57a60bb9d8003b696d510152fa0fe96d43a74cdc9c2757d58ce0381c474be8b"
    end
  end

  def install
    bin.install "opencircuit-engine", "opencircuit-server", "opencircuit-desktop"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/opencircuit-engine --version")
  end
end
