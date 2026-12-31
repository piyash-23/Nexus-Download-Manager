const $ = (id) => document.getElementById(id);
const tabId = Number(new URLSearchParams(location.search).get("tab"));
const currentTab = async () =>
  tabId ? chrome.tabs.get(tabId) : (await chrome.tabs.query({ active: true, currentWindow: true }))[0];
const say = (text) => { $("status").textContent = text; };
const LABELS = { Images: "Image", Videos: "Video", Audio: "Audio", Documents: "Document", Archives: "Archive", "Other/Unknown": "Other" };
const DEFAULTS = { mode: "ask", ignore: [], hidden: [], network: true, page: true, overlay: true, token: "" };
const picked = new Map();
let items = [], filter = null, tab;

const element = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const size = (n) => (n ? (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.ceil(n / 1024)} KB`) : "size unknown");
const nameOf = (i) => i.filename ?? (i.url.split("?")[0].split("/").pop() || i.url);
const shown = () => items.filter((i) => !filter || i.category === filter);

function updateButton() {
  $("selected").disabled = !picked.size || picked.size > 20;
  $("selected").textContent = picked.size > 20 ? `${picked.size} selected (20 max)` : `Download selected (${picked.size})`;
  $("all").checked = shown().length > 0 && shown().every((i) => picked.has(i.url));
}

function render() {
  $("filters").replaceChildren(...[null, "Videos", "Images", "Audio", "Documents", "Archives", "Other/Unknown"].map((group) => {
    const count = items.filter((i) => !group || i.category === group).length;
    const button = element("button", { textContent: `${group ? LABELS[group] : "All"} ${count}`, onclick: () => { filter = group; render(); } });
    button.setAttribute("aria-pressed", String(filter === group));
    return button;
  }));
  $("list").replaceChildren(...shown().map((i) => {
    const box = element("input", { type: "checkbox", checked: picked.has(i.url) });
    box.onchange = () => { box.checked ? picked.set(i.url, i) : picked.delete(i.url); updateButton(); };
    const meta = element("div", { className: "meta", textContent: [size(i.size), i.mime ?? LABELS[i.category], new URL(i.url).hostname].join(" · ") });
    return element("label", { className: "row", title: i.url }, box, element("span", {}, element("div", { textContent: nameOf(i) }), meta));
  }));
  updateButton();
}

/** Stored detections merged with a fresh page scan. */
async function load(fresh) {
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  const merged = new Map((tabs[tab.id] ?? []).filter((e) => (e.method ?? "GET") === "GET").map((e) => [e.url, e]));
  let note = "";
  if (fresh) {
    say("Scan in progress");
    const result = await chrome.tabs.sendMessage(tab.id, { type: "scan" }, { frameId: 0 }).catch(() => null);
    for (const i of result?.items ?? []) merged.set(i.url, { ...i, ...merged.get(i.url) });
    note = result ? `Scan complete${result.streams ? ", protected streams skipped" : ""}. ` : "Reload the page to scan it. ";
  }
  const { hidden } = await chrome.storage.local.get({ hidden: [] });
  items = [...merged.values()].filter((i) => !hidden.includes(i.category));
  say(`${note}${items.length} detected`);
  render();
}

async function connection() {
  const { token } = await chrome.storage.local.get({ token: "" });
  let text = "Disconnected: open Nexus";
  let ok = false;
  try {
    const res = await fetch("http://127.0.0.1:48921/ping", { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(3000) });
    ok = res.ok;
    text = ok ? "Connected" : res.status === 401 ? (token ? "Wrong token: fix" : "Token missing: add") : "Update Nexus";
  } catch {}
  $("connection").textContent = text;
  $("connection").classList.toggle("ok", ok);
}

$("connection").onclick = async () => {
  await connection();
  if (!$("connection").classList.contains("ok")) { $("settings").open = true; $("token").focus(); }
};
$("scan").onclick = () => load(true);
$("all").onchange = () => {
  shown().forEach((i) => ($("all").checked ? picked.set(i.url, i) : picked.delete(i.url)));
  render();
};
$("send").onclick = async () => say(await chrome.runtime.sendMessage({ type: "send", item: { url: tab.url, kind: "page", referrer: tab.url, title: tab.title } }));
$("selected").onclick = async () => {
  const list = [...picked.values()].map((i) => ({
    url: i.url, kind: "file", referrer: tab.url, filename: i.filename,
    title: i.category === "Videos" || i.category === "Audio" ? tab.title : null,
  }));
  say("Sending. Confirm each one in Nexus");
  say(await chrome.runtime.sendMessage({ type: "sendMany", items: list }));
};

(async () => {
  const s = await chrome.storage.local.get(DEFAULTS);
  for (const key of ["mode", "token"]) $(key).value = s[key];
  for (const key of ["page", "network", "overlay"]) $(key).checked = s[key];
  $("ignore").value = s.ignore.join("\n");
  $("types").replaceChildren(...NexusClassify.GROUPS.map((group) => {
    const box = element("input", { type: "checkbox", checked: !s.hidden.includes(group), value: group });
    box.onchange = () => chrome.storage.local.set({ hidden: [...$("types").querySelectorAll("input")].filter((b) => !b.checked).map((b) => b.value) });
    return element("label", {}, box, `${LABELS[group]} `);
  }));
  $("mode").onchange = () => chrome.storage.local.set({ mode: $("mode").value });
  for (const key of ["page", "network", "overlay"]) $(key).onchange = () => chrome.storage.local.set({ [key]: $(key).checked });
  $("ignore").onchange = () => chrome.storage.local.set({
    ignore: $("ignore").value.split(/[\s,]+/).map((d) => d.toLowerCase().replace(/^https?:\/\/|\/.*$/g, "")).filter(Boolean),
  });
  $("token").onchange = async () => { await chrome.storage.local.set({ token: $("token").value.trim() }); connection(); };
  tab = await currentTab();
  connection();
  load(!!tabId);
})();
