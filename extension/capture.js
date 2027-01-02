// Per-tab results with a cap and a TTL, plus the Ask / Auto-send / Off preference.
const TTL = 30 * 60_000, PER_TAB = 100, MAX_TABS = 30, GAP = 10_000;
let chain = Promise.resolve();
const later = (task) => (chain = chain.then(task).catch(() => {}));
const settings = () => chrome.storage.local.get({ mode: "ask", ignore: [], allow: [], hidden: [], network: true, page: true, overlay: true });

function ignored(url, list) {
  try {
    const host = new URL(url).hostname;
    return list.some((d) => host === d || host.endsWith(`.${d}`));
  } catch { return false; }
}
/** Blocked by the ignore list, or missing from a non-empty allow list. */
const excluded = (url, s) => ignored(url, s.ignore) || (s.allow.length > 0 && !ignored(url, s.allow));
const allowed = async (url) => {
  const s = await settings();
  return s.mode !== "off" && !excluded(url, s) ? s.mode : null;
};

/** Media seen before. Addresses are stored without queries, which can hold tokens. */
async function remember(pageUrl, found) {
  const media = found.filter((i) => i.category === "Videos" || i.category === "Audio");
  const page = NexusClassify.parse(pageUrl);
  if (!media.length || !page) return;
  const { history = [] } = await chrome.storage.local.get("history");
  const entries = new Map(history.map((h) => [h.id, h]));
  for (const item of media) {
    const name = item.title || item.filename || new URL(item.url).pathname.split("/").pop();
    const id = `${page.origin}${page.pathname}|${item.category}|${name}`;
    entries.delete(id);
    entries.set(id, { id, name, category: item.category, page: page.origin + page.pathname, at: Date.now() });
  }
  await chrome.storage.local.set({ history: [...entries.values()].slice(-200) });
}

const collect = (tabId, pageUrl, found) => later(async () => {
  if (!(await allowed(pageUrl))) return;
  const { hidden } = await settings();
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  const now = Date.now();
  const list = new Map((tabs[tabId] ?? []).filter((e) => now - e.at < TTL).map((e) => [e.id, e]));
  for (const item of found.slice(0, PER_TAB)) {
    const url = NexusClassify.parse(item.url);
    if (!url || hidden.includes(item.category)) continue;
    const id = NexusClassify.key(url);
    const known = Object.fromEntries(Object.entries(item).filter(([k, v]) => ["category", "filename", "method", "mime", "size", "title", "duration", "width", "height", "thumbnail"].includes(k) && v));
    list.set(id, { ...list.get(id), ...known, url: url.href, id, at: now });
  }
  delete tabs[tabId]; // re-insert as most recent
  tabs[tabId] = [...list.values()].slice(-PER_TAB);
  for (const old of Object.keys(tabs).slice(0, -MAX_TABS)) delete tabs[old];
  await chrome.storage.session.set({ tabs });
  await remember(pageUrl, found);
  await chrome.action.setBadgeText({ tabId, text: tabs[tabId].length ? String(tabs[tabId].length) : "" }).catch(() => {});
});

/** Only for downloads the browser itself started. The app still asks before downloading. */
const autoSend = (item) => later(async () => {
  if ((await allowed(item.referrer || item.url)) !== "auto") return;
  const { sent = [], lastSent = 0 } = await chrome.storage.session.get(["sent", "lastSent"]);
  const url = NexusClassify.parse(item.url);
  if (!url || Date.now() - lastSent < GAP || sent.includes(NexusClassify.key(url))) return;
  await chrome.storage.session.set({ sent: [...sent, NexusClassify.key(url)].slice(-200), lastSent: Date.now() });
  await report(await send(item));
});

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!sender.tab || sender.frameId !== 0) return;
  if (msg.type === "config") {
    Promise.all([allowed(sender.tab.url ?? sender.url), settings()]).then(([mode, s]) => reply({ enabled: !!mode && s.page }));
    return true;
  }
  if (msg.type === "found") collect(sender.tab.id, sender.url, msg.items);
});

chrome.tabs.onRemoved.addListener((tabId) => later(async () => {
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  delete tabs[tabId];
  await chrome.storage.session.set({ tabs });
}));

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !["mode", "ignore", "allow", "hidden", "page", "network", "overlay"].some((k) => k in changes)) return;
  later(async () => {
    await chrome.storage.session.set({ tabs: {} });
    for (const tab of await chrome.tabs.query({})) {
      chrome.action.setBadgeText({ tabId: tab.id, text: "" }).catch(() => {});
      chrome.tabs.sendMessage(tab.id, { type: "mode" }).catch(() => {});
    }
  });
});
