// Usage: node scripts/build-firefox.mjs  ->  dist-firefox/
import { cpSync, readFileSync, rmSync, writeFileSync } from "node:fs";

rmSync("dist-firefox", { recursive: true, force: true });
cpSync("extension", "dist-firefox", { recursive: true });
const manifest = JSON.parse(readFileSync("extension/manifest.json", "utf8"));
delete manifest.key;
manifest.background = { scripts: ["classify.js", "connect.js", "capture.js", "monitor.js", "background.js"] };
manifest.browser_specific_settings = { gecko: { id: "nexus@downloader.local", strict_min_version: "128.0" } };
writeFileSync("dist-firefox/manifest.json", JSON.stringify(manifest, null, 2));
console.log("Firefox build written to dist-firefox/");
