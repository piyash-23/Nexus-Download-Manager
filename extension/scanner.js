// Auto mode observes the top frame and reports new items. Otherwise a scan observes for a minute.
(() => {
  const SELECTOR = "img, video, audio, source, a[href], area[href], iframe, object, embed, [data-url], [data-download-url]";
  const WATCHED = ["src", "srcset", "href", "data", "poster", "data-src", "data-lazy-src", "data-url", "data-download-url"];
  const LIMIT = 1000;
  const items = new Map();
  const pending = new Set();
  let observer, flushTimer, stopTimer, page, streams = 0, auto = false;
  const reported = new Set();

  /** Largest candidate of a srcset. Commas inside URLs are preserved. */
  function largest(srcset = "") {
    let best = null, size = -1, i = 0;
    const s = srcset ?? "";
    while (i < s.length) {
      while (/[\s,]/.test(s[i] ?? "")) i++;
      let start = i;
      while (i < s.length && !/\s/.test(s[i])) i++;
      let url = s.slice(start, i), descriptor = "";
      if (url.endsWith(",")) url = url.replace(/,+$/, "");
      else {
        start = i;
        while (i < s.length && s[i] !== ",") i++;
        descriptor = s.slice(start, i).trim();
      }
      const n = parseFloat(descriptor) || 1;
      if (url && n > size) [best, size] = [url, n];
    }
    return best;
  }

  /** Title, length, size and poster, when the player has loaded them. */
  function describe(el) {
    const media = el.closest("video, audio");
    if (!media) return {};
    const poster = media.getAttribute("poster");
    const found = {
      title: NexusClassify.title(document, media),
      duration: Number.isFinite(media.duration) ? Math.round(media.duration) : 0,
      width: media.videoWidth, height: media.videoHeight,
      thumbnail: poster ? NexusClassify.parse(poster, media.baseURI)?.href : null,
    };
    return Object.fromEntries(Object.entries(found).filter(([, v]) => v));
  }

  function add(el, raw, hint, extra = {}) {
    if (!raw || items.size >= LIMIT) return;
    if (raw.startsWith("blob:")) { streams++; return; }
    const url = NexusClassify.parse(raw, el.baseURI);
    if (!url) return;
    const filename = el.getAttribute("download") || "";
    const download = el.hasAttribute("download") || el.hasAttribute("data-download-url") || !!extra.download;
    // An HTML page is never listed because of the element that points at it.
    const guess = NexusClassify.isPage(url) && !["IMG", "VIDEO", "AUDIO", "SOURCE"].includes(el.tagName) ? null : hint;
    const category = NexusClassify.category(url, { filename, hint: guess, download });
    if (!category) return;
    const id = NexusClassify.key(url);
    const known = items.get(id);
    const meta = category === "Videos" || category === "Audio" ? describe(el) : {};
    items.set(id, { url: url.href, category, filename: filename || null, ...known, ...meta });
  }

  const mime = (type = "") => ({ image: "Images", video: "Videos", audio: "Audio" })[type?.split("/")[0]] ?? null;
  const data = (el) => el.getAttribute("data-lazy-src") || el.getAttribute("data-src");

  function inspect(el) {
    const get = (name) => el.getAttribute(name);
    switch (el.tagName) {
      case "IMG": {
        const set = largest(get("data-srcset") || (el.closest("picture") ? "" : get("srcset")));
        add(el, set || data(el) || el.currentSrc || get("src"), "Images");
        break;
      }
      case "VIDEO":
      case "AUDIO": {
        const hint = el.tagName === "VIDEO" ? "Videos" : "Audio";
        for (const raw of [el.currentSrc, get("src"), data(el), get("data-url")]) add(el, raw, hint);
        add(el, get("poster"), "Images");
        break;
      }
      case "SOURCE": {
        const parent = el.parentElement?.tagName;
        if (parent === "PICTURE") break; // the <img> reports the chosen variant
        const hint = mime(get("type")) ?? (parent === "AUDIO" ? "Audio" : "Videos");
        add(el, data(el) || get("src") || largest(get("srcset")), hint);
        break;
      }
      case "A":
      case "AREA": {
        const button = /(^|[\s_-])(download|btn-download)([\s_-]|$)/i.test(`${el.className} ${el.id}`);
        add(el, get("href"), null, { download: button && !NexusClassify.isPage(NexusClassify.parse(get("href"), el.baseURI) ?? location) });
        break;
      }
      case "IFRAME":
        add(el, get("src") || data(el), null);
        try { if (el.contentDocument) walk(el.contentDocument); } catch {} // cross-origin
        break;
      case "OBJECT":
      case "EMBED":
        add(el, get("data") || get("src"), mime(get("type")));
        break;
    }
    add(el, get("data-download-url"), null, { download: true });
    if (!["VIDEO", "AUDIO"].includes(el.tagName)) add(el, get("data-url"), null);
  }

  function walk(root) {
    if (root.matches?.(SELECTOR)) inspect(root);
    for (const el of root.querySelectorAll?.(SELECTOR) ?? []) {
      if (items.size >= LIMIT) break;
      inspect(el);
    }
  }

  function flush() {
    clearTimeout(flushTimer);
    flushTimer = undefined;
    for (const node of pending) if (node.isConnected) walk(node);
    pending.clear();
    if (auto) publish();
  }

  function publish() {
    if (page !== location.href) { // single-page navigation
      page = location.href;
      items.clear();
      reported.clear();
      walk(document);
    }
    const fresh = [...items].filter(([id]) => !reported.has(id)).slice(0, 50);
    if (!fresh.length) return;
    fresh.forEach(([id]) => reported.add(id));
    chrome.runtime.sendMessage({ type: "found", items: fresh.map(([, item]) => item) }).catch(() => {});
  }

  async function configure() {
    if (window !== top) return;
    const config = await chrome.runtime.sendMessage({ type: "config" }).catch(() => null);
    stop();
    auto = !!config?.enabled;
    if (auto) {
      scan();
      publish();
    }
  }

  function stop() {
    auto = false;
    observer?.disconnect();
    observer = undefined;
    clearTimeout(flushTimer);
    flushTimer = undefined;
    pending.clear();
    items.clear();
    reported.clear();
  }

  function scan() {
    if (page !== location.href && !auto) stop();
    page = location.href;
    streams = 0;
    flush();
    walk(document);
    observer ??= new MutationObserver((records) => {
      for (const r of records) {
        for (const node of r.type === "attributes" ? [r.target] : r.addedNodes) {
          if (node.nodeType === 1 && pending.size < 500) pending.add(node);
        }
      }
      flushTimer ??= setTimeout(flush, document.hidden ? 5000 : 1000); // throttle
    });
    observer.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: WATCHED });
    clearTimeout(stopTimer);
    if (!auto) stopTimer = setTimeout(stop, 60_000);
    return { items: [...items.values()], streams, truncated: items.size >= LIMIT };
  }

  chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
    if (msg.type === "scan") reply(scan());
    if (msg.type === "mode") configure();
  });
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", configure, { once: true });
  else configure();
})();
