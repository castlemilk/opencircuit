// What is in the site's menu. The look and the behaviour are in web/design/menu.css and menu.js.
import { menu } from "../design/menu.js";

const PANELS = {
  studio: {
    rows: [
      ["./index.html", "Browser studio", "Nothing to install. It runs in this browser.", "studio"],
      ["./studio.html#download", "Desktop app", "Native on macOS, Windows and Linux.", "desktop"],
      ["./landing.html#views", "Five ways to look", "Studio, copper, heat, ink and blueprint.", "heat"],
    ],
    all: ["./studio.html", "Everything the studio does"], big: ["./index.html", "Open a board in 3D", "board"],
  },
  spec: {
    rows: [
      ["./spec.html#circuit-ir", "Board file", "One text file holds the whole design.", "copper"],
      ["./spec.html#ocspec", "Part file", "Pads, pins and limits from the data sheet.", "part"],
      ["./landing.html#spec", "Write one here", "The engine checks it as you type.", "lamp"],
    ],
    all: ["./spec.html", "Read the whole spec"], big: ["./spec.html#board", "Four layers, written down", "layers"],
  },
  docs: {
    rows: [
      ["./docs.html#quickstart", "Quick start", "The whole stack on your own machine.", "draw"],
      ["./docs.html#sdks-gateway", "Libraries and API", "TypeScript, Python, Go, REST and gRPC.", "ink"],
      ["./docs.html#layout-drc-cam", "Rules and fabrication", "What gets checked, and what comes out.", "gerber"],
    ],
    all: ["./docs.html", "All the docs"], big: ["./mcp.html", "Hand your board to an agent", "macro"],
  },
};
menu(document.querySelector(".menubar"), PANELS, { small: (n) => `./site/board/menu/s-${n}.webp`, large: (n) => `./site/board/menu/${n}.webp` });
