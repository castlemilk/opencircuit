cask "opencircuit" do
  arch arm: "arm64", intel: "x64"

  version "0.10.0"
  sha256 arm:   "376cc0b0cdb3ea7aaa3d3b68914f9be6c4b16729c63d7148f57a4a5893bd1c50",
         intel: "d28f5b634998e6bf465d929a632309562ba937fce40dbfbd6eee33a77ca4a2e1"

  url "https://github.com/castlemilk/opencircuit/releases/download/v#{version}/opencircuit-v#{version}-macos-#{arch}.dmg"
  name "OpenCircuit"
  desc "Text-first 3D/2D PCB CAD studio, nonlinear MNA simulator, and 26-tool MCP server"
  homepage "https://opencircuit.beneb.systems/"

  livecheck do
    url :url
    strategy :github_latest
  end

  app "OpenCircuit.app"
  binary "#{appdir}/OpenCircuit.app/Contents/MacOS/opencircuit-engine"
  binary "#{appdir}/OpenCircuit.app/Contents/MacOS/opencircuit-server"

  zap trash: [
    "~/.opencircuit",
    "~/Library/Application Support/OpenCircuit",
  ]
end
