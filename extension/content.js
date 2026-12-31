// Reads the page only when asked by the extension. Sends nothing on its own.
const ATTRS = ["data-download-url", "data-url", "data-src", "href", "src", "poster"];
let target = null;
addEventListener("contextmenu", (e) => { target = e.composedPath()[0]; }, true);

// Only the fact of a click is reported, to relate it to a download that follows.
addEventListener("click", (e) => { if (e.isTrusted) chrome.runtime.sendMessage({ type: "click" }).catch(() => {}); }, true);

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

chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
  if (msg.type === "inspect") reply(target ? read(target) : []);
  if (msg.type === "title") {
    const media = target?.closest?.("video, audio");
    reply(media?.title || media?.getAttribute("aria-label")
      || document.querySelector('meta[property="og:title"]')?.content || document.title || null);
  }
  if (msg.type === "saveBlob") {
    // A MediaSource stream makes fetch fail, which is reported as not extractable.
    fetch(msg.url).then((r) => r.blob()).then((blob) => {
      const a = document.createElement("a");
      const ext = blob.type.split("/")[1]?.replace(/[^a-z0-9]/gi, "").slice(0, 5) || "bin";
      a.href = msg.url;
      a.download = `${(msg.name || "nexus-blob").slice(0, 80)}.${ext}`;
      a.click();
      reply(true);
    }).catch(() => reply(false));
    return true;
  }
});
