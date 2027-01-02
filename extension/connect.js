// Pairing through Native Messaging, connection status and the offline queue.
const BRIDGE = "http://127.0.0.1:48921";

async function pair() {
  try {
    const reply = await chrome.runtime.sendNativeMessage("com.nexus.downloader", { type: "hello" });
    if (!reply?.token) return null;
    await chrome.storage.local.set({ token: reply.token });
    return reply.token;
  } catch { return null; } // host not registered: the manually pasted token still works
}

/** Authenticated request that re-pairs once if the token is missing or stale. */
async function bridge(path, options = {}) {
  let { token = "" } = await chrome.storage.local.get("token");
  token ||= (await pair()) ?? "";
  const call = (t) => fetch(BRIDGE + path, { ...options, headers: { ...options.headers, Authorization: `Bearer ${t}` } });
  const response = await call(token);
  if (response.status !== 401) return response;
  const fresh = await pair();
  return fresh && fresh !== token ? call(fresh) : response;
}

async function enqueue(item) {
  const { pending = [] } = await chrome.storage.local.get("pending");
  const rest = pending.filter((p) => p.item.url !== item.url);
  await chrome.storage.local.set({ pending: [...rest, { item, at: Date.now() }].slice(-20) });
}

function offlineNotice() {
  chrome.notifications?.create("nexus-offline", {
    type: "basic", iconUrl: "icon.png", title: "Nexus Downloader is not running",
    message: "The link will be sent when you open the app.",
  });
}

let checking;
/** "connected", "unpaired" or "offline". Sends queued links once connected. */
function checkConnection() {
  checking ??= (async () => {
    let state = "offline";
    try {
      const response = await bridge("/ping", { signal: AbortSignal.timeout(3000) });
      state = response.ok ? "connected" : "unpaired";
    } catch {}
    await chrome.action.setBadgeText({ text: state === "connected" ? "" : "off" });
    await chrome.action.setTitle({ title: `Nexus Downloader: ${state}` });
    if (state === "connected") {
      const { pending = [] } = await chrome.storage.local.get("pending");
      if (pending.length) {
        await chrome.storage.local.set({ pending: [] });
        for (const p of pending.filter((p) => Date.now() - p.at < 86_400_000)) await send({ ...p.item, queued: true });
      }
    }
    return state;
  })().finally(() => { checking = undefined; });
  return checking;
}

chrome.alarms?.create("nexus-ping", { periodInMinutes: 1 });
chrome.alarms?.onAlarm.addListener((alarm) => { if (alarm.name === "nexus-ping") checkConnection(); });
chrome.runtime.onStartup?.addListener(() => checkConnection());
chrome.runtime.onInstalled.addListener(() => checkConnection());
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (msg.type !== "status" || !sender.url?.startsWith(chrome.runtime.getURL(""))) return;
  checkConnection().then(reply);
  return true;
});
