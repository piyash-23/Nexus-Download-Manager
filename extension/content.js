// Reads the page only when asked by the extension. Sends nothing on its own.
const ATTRS = ["data-download-url", "data-url", "data-src", "href", "src", "poster"];
const FILE = /\.(zip|7z|rar|gz|xz|tar|iso|exe|msi|dmg|pkg|apk|deb|pdf|docx?|xlsx|pptx|mp4|mkv|webm|mov|avi|mp3|m4a|flac|ogg|wav|jpe?g|png|gif|webp)$/i;
let target = null;
addEventListener("contextmenu", (e) => { target = e.composedPath()[0]; }, true);

const absolute = (value) => {
  try {
    const u = new URL(value, document.baseURI);
    return /^https?:$/.test(u.protocol) ? u.href : null;
  } catch { return null; }
};

function read(el) {
  const media = el.closest?.("video, audio") ?? el.querySelector?.("video, audio");
  const anchor = el.closest?.("a[href], area[href]");
  const found = [];
  for (const node of [el, media, media?.querySelector("source"), anchor]) {
    if (!node?.getAttribute) continue;
    for (const attr of ["currentSrc", ...ATTRS]) {
      const raw = attr === "currentSrc" ? node.currentSrc : node.getAttribute(attr);
      const url = raw && absolute(raw);
      if (url) found.push({ url, attr, tag: node.tagName.toLowerCase(), filename: node.getAttribute("download") || null });
    }
  }
  return found;
}

function scan() {
  const seen = new Map();
  for (const el of document.querySelectorAll("a[href], video, audio, source, img, [data-url], [data-download-url]")) {
    for (const item of read(el)) {
      let path = "";
      try { path = new URL(item.url).pathname; } catch {}
      if (FILE.test(path) || item.filename) seen.set(item.url, item);
    }
    if (seen.size >= 100) break;
  }
  return [...seen.values()];
}

chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
  if (msg.type === "inspect") reply(target ? read(target) : []);
  if (msg.type === "scan") reply(scan());
});
