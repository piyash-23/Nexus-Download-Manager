importScripts("classify.js", "capture.js", "monitor.js");

const SITES = ["youtube.com", "youtu.be", "facebook.com", "fb.watch", "instagram.com", "tiktok.com",
  "x.com", "twitter.com", "vimeo.com", "dailymotion.com", "twitch.tv"];
const web = (u) => typeof u === "string" && /^https?:\/\//i.test(u);
const mediaSite = (u) => {
  try {
    const host = new URL(u).hostname.replace(/\.$/, "");
    return SITES.some((s) => host === s || host.endsWith(`.${s}`));
  } catch { return false; }
};

// Keeps the token out of reach of content scripts.
chrome.storage.local.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" });

async function send(item) {
  if (!web(item.url)) return "No downloadable http link here";
  if (item.kind === "page" && !mediaSite(item.url)) return "This is a web page, not a file. Use Scan page";
  const { token = "" } = await chrome.storage.local.get("token");
  try {
    const res = await fetch("http://127.0.0.1:48921/add", {
      method: "POST",
      headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
      body: JSON.stringify({
        url: item.url, kind: item.kind,
        referrer: web(item.referrer) && item.referrer.length <= 8192 ? item.referrer : null,
        filename: item.filename ?? null,
        v: 2, userAgent: navigator.userAgent, userInitiated: !item.auto,
      }),
    });
    if (res.ok) return "Sent";
    const { error } = await res.json().catch(() => ({}));
    return error ?? `Rejected (${res.status})`;
  } catch {
    return "Nexus Downloader is not running";
  }
}

async function report(result) {
  await chrome.action.setBadgeText({ text: result === "Sent" ? "OK" : "!" });
  await chrome.action.setTitle({ title: result });
  setTimeout(() => chrome.action.setBadgeText({ text: "" }), 4000);
}

/** Picks what to send for a context menu click. */
function choose(menu, info, found = []) {
  const referrer = info.frameUrl ?? info.pageUrl;
  const pick = (url, kind) => ({ url, kind, referrer, filename: found.find((f) => f.url === url)?.filename });
  if (menu === "link") {
    const data = found.find((f) => f.attr === "data-download-url");
    return pick(data?.url ?? info.linkUrl, "file");
  }
  if (menu === "selection") return pick(info.selectionText?.match(/https?:\/\/[^\s"'<>]+/)?.[0], "file");
  if (menu === "page") return pick(info.pageUrl, "page");
  // image, video, audio
  const tags = menu === "image" ? ["img"] : ["video", "audio", "source"];
  const url = [info.srcUrl, ...found.filter((f) => tags.includes(f.tag) && f.attr !== "poster").map((f) => f.url)].find(web);
  if (url) return pick(url, menu);
  // Streams (blob:) cannot be handed over; a supported site page can.
  return pick(info.pageUrl, "page");
}

const MENUS = [
  ["link", "Download link with Nexus", "link"], ["image", "Download image with Nexus", "image"],
  ["video", "Download video with Nexus", "video"], ["audio", "Download audio with Nexus", "audio"],
  ["selection", "Download selected link with Nexus", "selection"],
  ["page", "Send page video to Nexus", "page"], ["scan", "Scan page for downloads", "page"],
];

chrome.runtime.onInstalled.addListener(() => chrome.contextMenus.removeAll(() =>
  MENUS.forEach(([id, title, context]) => chrome.contextMenus.create({ id, title, contexts: [context] }))));

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId === "scan") {
    chrome.windows.create({ url: `popup.html?tab=${tab.id}`, type: "popup", width: 340, height: 480 });
    return;
  }
  const found = await chrome.tabs.sendMessage(tab.id, { type: "inspect" }, { frameId: info.frameId ?? 0 }).catch(() => []);
  report(await send(choose(info.menuItemId, info, found)));
});

// Runs here because the popup closes as soon as the app takes focus.
async function sendMany(items) {
  let sent = 0, last = "";
  for (const item of items.slice(0, 20)) {
    last = await send(item);
    if (last === "Sent") sent++;
    else if (/running|token/i.test(last)) break;
  }
  const result = sent === items.length ? "Sent" : `Sent ${sent} of ${items.length}. ${last === "Sent" ? "" : last}`;
  await report(result);
  return result;
}

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!sender.url?.startsWith(chrome.runtime.getURL(""))) return;
  if (msg.type !== "send" && msg.type !== "sendMany") return;
  (msg.type === "send" ? send(msg.item) : sendMany(msg.items)).then(reply);
  return true;
});
