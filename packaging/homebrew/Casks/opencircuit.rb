cask "opencircuit" do
  arch arm: "arm64", intel: "x64"

  version "0.11.0"
  sha256 arm:   "809e707357df509f3da9d44c2f439e53fb3bb7efb83ffbd943f4d8aa9c9d73f8",
         intel: "3a046869c57d1848d8ca126a14c8bf22a2794a86c4c7d45172a83ff18af149d1"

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
