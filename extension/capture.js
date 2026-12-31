// Per-tab results with a cap and a TTL, plus the Ask / Auto-send / Off preference.
const TTL = 30 * 60_000, PER_TAB = 100, MAX_TABS = 30, GAP = 10_000;
let chain = Promise.resolve();
const later = (task) => (chain = chain.then(task).catch(() => {}));
const settings = () => chrome.storage.local.get({ mode: "ask", ignore: [] });

function ignored(url, list) {
  try {
    const host = new URL(url).hostname;
    return list.some((d) => host === d || host.endsWith(`.${d}`));
  } catch { return false; }
}
const allowed = async (url) => {
  const { mode, ignore } = await settings();
  return mode !== "off" && !ignored(url, ignore) ? mode : null;
};

const collect = (tabId, pageUrl, found) => later(async () => {
  if (!(await allowed(pageUrl))) return;
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  const now = Date.now();
  const list = new Map((tabs[tabId] ?? []).filter((e) => now - e.at < TTL).map((e) => [e.id, e]));
  for (const item of found.slice(0, PER_TAB)) {
    const url = NexusClassify.parse(item.url);
    if (!url) continue;
    const id = NexusClassify.key(url);
    list.set(id, { url: url.href, category: item.category, filename: item.filename ?? null, method: item.method, id, at: now });
  }
  delete tabs[tabId]; // re-insert as most recent
  tabs[tabId] = [...list.values()].slice(-PER_TAB);
  for (const old of Object.keys(tabs).slice(0, -MAX_TABS)) delete tabs[old];
  await chrome.storage.session.set({ tabs });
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
    allowed(sender.tab.url ?? sender.url).then((mode) => reply({ enabled: !!mode }));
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
  if (area !== "local" || (!changes.mode && !changes.ignore)) return;
  later(async () => {
    await chrome.storage.session.set({ tabs: {} });
    for (const tab of await chrome.tabs.query({})) {
      chrome.action.setBadgeText({ tabId: tab.id, text: "" }).catch(() => {});
      chrome.tabs.sendMessage(tab.id, { type: "mode" }, { frameId: 0 }).catch(() => {});
    }
  });
});
