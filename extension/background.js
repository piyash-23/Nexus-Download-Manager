// Firefox lists these in its manifest instead.
if (typeof importScripts === "function") importScripts("classify.js", "connect.js", "capture.js", "monitor.js");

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

/** data: stays in the browser. blob: is only readable by its page. */
async function local(url, tabId, frameId, title) {
  if (url.startsWith("data:")) {
    const { ext, error } = NexusClassify.data(url);
    if (error) return error;
    const name = (title ?? "").replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").replace(/^[. ]+|[. ]+$/g, "").slice(0, 80) || "nexus-data";
    await chrome.downloads.download({ url, filename: `${name}.${ext}` });
    return "Saved by the browser";
  }
  const saved = await chrome.tabs.sendMessage(tabId, { type: "saveBlob", url, name: title }, { frameId }).catch(() => null);
  return saved ? "Saved by the browser" : "This is a protected or streaming blob: and cannot be saved";
}

async function send(item) {
  if (!web(item.url)) return "No downloadable http link here";
  if (item.kind === "page" && !mediaSite(item.url)) return "This is a web page, not a file. Use Scan page";
  try {
    const res = await bridge("/add", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        url: item.url, kind: item.kind,
        referrer: web(item.referrer) && item.referrer.length <= 8192 ? item.referrer : null,
        filename: item.filename ?? null,
        title: item.title ?? null,
        v: 2, userAgent: navigator.userAgent, userInitiated: !item.auto,
      }),
    });
    if (res.ok) return "Sent";
    const { error } = await res.json().catch(() => ({}));
    return error ?? `Rejected (${res.status})`;
  } catch {
    // Links the person chose wait for the app. Automatic captures are dropped.
    if (item.auto) return "Nexus Downloader is not running";
    await enqueue(item);
    if (!item.queued) offlineNotice();
    return "Nexus is not running. The link will be sent when it opens";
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

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    if (chrome.runtime.lastError) {
      console.error("Context menu error:", chrome.runtime.lastError.message);
      return;
    }

    MENUS.forEach(([id, title, context]) => {
      chrome.contextMenus.create({
        id,
        title,
        contexts: [context]
      });
    });
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId === "scan") {
    chrome.windows.create({ url: `popup.html?tab=${tab.id}`, type: "popup", width: 340, height: 480 });
    return;
  }
  const found = await chrome.tabs.sendMessage(tab.id, { type: "inspect" }, { frameId: info.frameId ?? 0 }).catch(() => []);
  const frameId = info.frameId ?? 0;
  const title = (await chrome.tabs.sendMessage(tab.id, { type: "title" }, { frameId }).catch(() => null)) ?? tab.title;
  const raw = info.menuItemId === "link" ? info.linkUrl : info.srcUrl;
  // A supported site's player uses blob:, so its page URL is sent instead.
  if (/^(data|blob):/.test(raw ?? "") && !(raw.startsWith("blob:") && mediaSite(info.pageUrl))) {
    return report(await local(raw, tab.id, frameId, title));
  }
  report(await send({ ...choose(info.menuItemId, info, found), title }));
});

// Runs here because the popup closes as soon as the app takes focus.
async function sendMany(items) {
  let sent = 0, last = "";
  for (const item of items.slice(0, 20)) {
    last = await send(item);
    if (last === "Sent") sent++;
    else if (/token/i.test(last)) break;
  }
  const result = sent === items.length ? "Sent" : `Sent ${sent} of ${items.length}. ${last === "Sent" ? "" : last}`;
  await report(result);
  return result;
}

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
 if (!sender.tab && !sender.url?.startsWith(chrome.runtime.getURL(""))) {
  return;
}
  if (msg.type !== "send" && msg.type !== "sendMany") return;
  (msg.type === "send" ? send(msg.item) : sendMany(msg.items)).then(reply);
  return true;
});

/** A site page gives yt-dlp every quality. Otherwise use the file, or the stream behind a blob: player. */
async function overlayTarget(src, tabUrl, tabId) {
  if (mediaSite(tabUrl)) return { url: tabUrl, kind: "page" };
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  const stream = (tabs[tabId] ?? []).find((e) => /\.(m3u8|mpd)(\?|$)/i.test(e.url));
  if (src?.startsWith("blob:") || !web(src)) return stream ? { url: stream.url, kind: "file" } : null;
  return { url: src, kind: "video" };
}

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!sender.tab || (msg.type !== "overlayConfig" && msg.type !== "overlaySend")) return;
  (async () => {
    if (msg.type === "overlayConfig") {
      const s = await settings();
      return reply({ enabled: s.mode !== "off" && s.overlay && !excluded(sender.tab.url, s) });
    }
    const target = await overlayTarget(msg.src, sender.tab.url, sender.tab.id);
    if (!target) return reply("No stream found. Play the video first");
    reply(await send({ ...target, referrer: sender.url, title: String(msg.title ?? "").slice(0, 200) || null }));
  })().catch(() => reply("Could not send"));
  return true;
});
