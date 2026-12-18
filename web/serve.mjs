import { createReadStream, existsSync, statSync } from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const WEB_DIR = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.OPENCIRCUIT_WEB_PORT || 5178);
const HOST = process.env.OPENCIRCUIT_WEB_HOST || "127.0.0.1";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".gif": "image/gif",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
  ".yaml": "text/yaml; charset=utf-8",
};

const ROUTE_ALIASES = {
  "/": "index.html",
  "/studio": "index.html",
  "/studio/": "index.html",
  "/landing": "landing.html",
  "/landing/": "landing.html",
  "/studio-features": "studio.html",
  "/studio-features/": "studio.html",
  "/download": "studio.html",
  "/download/": "studio.html",
  "/product": "studio.html",
  "/product/": "studio.html",
  "/components": "components.html",
  "/components/": "components.html",
  "/library": "components.html",
  "/library/": "components.html",
  "/spec": "spec.html",
  "/spec/": "spec.html",
  "/docs": "docs.html",
  "/docs/": "docs.html",
  "/mcp": "mcp.html",
  "/mcp/": "mcp.html",
};

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  if (urlPath === "/_opencircuit_web_ready") {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify({ ok: true, app: "opencircuit-web-studio" }));
    return;
  }
  const rel = ROUTE_ALIASES[urlPath] || urlPath.replace(/^\/+/, "");
  const fullPath = path.resolve(WEB_DIR, rel);

  if (!fullPath.startsWith(WEB_DIR) || !existsSync(fullPath) || statSync(fullPath).isDirectory()) {
    res.writeHead(404, { "Content-Type": "text/plain" });
    res.end("Not Found");
    return;
  }

  const ext = path.extname(fullPath);
  const stat = statSync(fullPath);
  const contentType = MIME[ext] || "application/octet-stream";
  const baseHeaders = {
    "Content-Type": contentType,
    "Accept-Ranges": "bytes",
    "Cache-Control": "no-cache",
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Embedder-Policy": "require-corp",
    "Cross-Origin-Resource-Policy": "same-origin",
  };

  const rangeHeader = req.headers.range;
  if (rangeHeader && /^bytes=\d*-\d*$/.test(rangeHeader)) {
    const [startStr, endStr] = rangeHeader.replace(/^bytes=/, "").split("-");
    const start = startStr ? Math.min(Number(startStr), stat.size - 1) : 0;
    const end = endStr ? Math.min(Number(endStr), stat.size - 1) : stat.size - 1;
    if (start <= end && start >= 0) {
      res.writeHead(206, {
        ...baseHeaders,
        "Content-Range": `bytes ${start}-${end}/${stat.size}`,
        "Content-Length": end - start + 1,
      });
      createReadStream(fullPath, { start, end }).pipe(res);
      return;
    }
  }

  res.writeHead(200, {
    ...baseHeaders,
    "Content-Length": stat.size,
  });
  createReadStream(fullPath).pipe(res);
});

server.listen(PORT, HOST, () => {
  console.log(`OpenCircuit Web Studio (Rust/WASM + WebGPU/WebGL2) listening on http://${HOST}:${PORT}`);
});
