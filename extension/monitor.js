// Observes only: never blocks or changes requests, never reads request headers or bodies.
// Off by default. Results live in memory-backed session storage.
const LIMIT = 100;
const SEGMENT = /\.(ts|m4s)$/i;
const FILE_MIME = {
  "application/vnd.apple.mpegurl": "Videos", "application/x-mpegurl": "Videos", "audio/mpegurl": "Videos",
  "application/dash+xml": "Videos", "application/pdf": "Documents", "application/msword": "Documents", "application/zip": "Archives",
  "application/x-zip-compressed": "Archives", "application/x-7z-compressed": "Archives",
  "application/vnd.rar": "Archives", "application/gzip": "Archives",
  "application/x-msdownload": "Other/Unknown", "application/vnd.android.package-archive": "Other/Unknown",
};

const isOn = () => chrome.storage.local.get({ mode: "ask", network: true }).then((s) => s.mode !== "off" && s.network);
let enabled = isOn();
const redirects = new Map(); // requestId -> first URL
const clicks = new Map(); // tabId -> time
let queue = Promise.resolve(); // serializes storage writes

function update(change) {
  queue = queue.then(async () => {
    const { seen = [] } = await chrome.storage.session.get("seen");
    await chrome.storage.session.set({ seen: change(seen).slice(-LIMIT) });
  }).catch(() => {});
  return queue;
}

const save = (entry) => update((seen) => {
  const old = seen.find((e) => e.id === entry.id);
  const known = Object.fromEntries(Object.entries(entry).filter(([, v]) => v !== null && v !== ""));
  return [...seen.filter((e) => e !== old), { ...old, ...known }];
});

function dispositionName(value = "") {
  const extended = /filename\*\s*=\s*[\w-]*''([^;]+)/i.exec(value)?.[1];
  if (extended) { try { return decodeURIComponent(extended.trim()); } catch {} }
  return /filename\s*=\s*(?:"([^"]*)"|([^;]+))/i.exec(value)?.slice(1).find(Boolean)?.trim() ?? null;
}

function classify(url, mime, filename, attachment, type) {
  const media = mime.startsWith("video/") ? "Videos" : mime.startsWith("audio/") ? "Audio" : null;
  if (SEGMENT.test(url.pathname) || mime === "video/mp2t" || mime === "video/iso.segment") return null;
  if (mime.startsWith("text/html") && !attachment) return null;
  // Page images are left to Scan page; keep only ones opened or downloaded directly.
  if (mime.startsWith("image/") && !attachment && type !== "main_frame") return null;
  const hint = media ?? FILE_MIME[mime] ?? (mime.startsWith("image/") ? "Images" : null);
  return NexusClassify.category(url, { filename: filename ?? "", hint, download: attachment });
}

chrome.webRequest.onBeforeRedirect.addListener((d) => {
  if (redirects.size > 200) redirects.clear();
  if (!redirects.has(d.requestId)) redirects.set(d.requestId, d.url);
}, { urls: ["http://*/*", "https://*/*"] });

chrome.webRequest.onErrorOccurred.addListener((d) => redirects.delete(d.requestId), { urls: ["http://*/*", "https://*/*"] });

chrome.webRequest.onHeadersReceived.addListener((d) => {
  if (d.statusCode >= 300 && d.statusCode < 400) return;
  const first = redirects.get(d.requestId) ?? null;
  redirects.delete(d.requestId);
  const at = Date.now();
  enabled.then((on) => {
    const url = NexusClassify.parse(d.url);
    if (!on || !url || url.host === "127.0.0.1:48921" || ![200, 206].includes(d.statusCode)) return;
    const header = (name) => d.responseHeaders?.find((h) => h.name.toLowerCase() === name)?.value ?? "";
    const mime = header("content-type").split(";")[0].trim().toLowerCase();
    const disposition = header("content-disposition");
    const filename = dispositionName(disposition);
    const category = classify(url, mime, filename, /^\s*attachment/i.test(disposition), d.type);
    if (!category) return;
    const total = /\/(\d+)$/.exec(header("content-range"))?.[1] ?? (d.statusCode === 200 ? header("content-length") : "");
    save({
      id: NexusClassify.key(url), url: url.href, originalUrl: first, method: d.method, type: d.type,
      initiator: d.initiator ?? null, mime, filename, size: Number(total) || null, category,
      tabId: d.tabId, clicked: at - (clicks.get(d.tabId) ?? 0) < 5000,
    });
    if (d.tabId >= 0) collect(d.tabId, d.initiator ?? url.href, [{ url: url.href, category, filename, method: d.method, mime, size: Number(total) || null }]);
  });
}, {
  urls: ["http://*/*", "https://*/*"],
  types: ["main_frame", "sub_frame", "media", "xmlhttprequest", "object", "image", "other"],
}, ["responseHeaders"]);

chrome.downloads.onCreated.addListener(async (item) => {
  if (!(await enabled)) return;
  const url = NexusClassify.parse(item.finalUrl || item.url);
  if (!url || item.state !== "in_progress") return;
  const filename = item.filename.split(/[\\/]/).pop() || null;
  const id = NexusClassify.key(url);
  save({
    id, url: url.href, downloadId: item.id, mime: item.mime || null, filename,
    size: item.totalBytes > 0 ? item.totalBytes : null, referrer: item.referrer || null,
    category: NexusClassify.category(url, { filename: filename ?? "", download: true }),
  });
  if (!(item.mime || "").startsWith("text/html")) {
    autoSend({ url: url.href, kind: "file", referrer: item.referrer, filename, auto: true });
  }
});

chrome.downloads.onChanged.addListener((delta) => {
  const filename = delta.filename?.current?.split(/[\\/]/).pop();
  if (filename) update((seen) => seen.map((e) => (e.downloadId === delta.id ? { ...e, filename } : e)));
});

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || (!changes.mode && !changes.network)) return;
  enabled = isOn();
  enabled.then((on) => { if (!on) { clicks.clear(); update(() => []); } });
});

chrome.tabs.onRemoved.addListener((tabId) => {
  clicks.delete(tabId);
  update((seen) => seen.filter((e) => e.tabId !== tabId));
});

chrome.runtime.onMessage.addListener((msg, sender) => {
  if (msg.type === "click" && sender.tab) clicks.set(sender.tab.id, Date.now());
});
