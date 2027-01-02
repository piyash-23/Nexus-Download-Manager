const $ = (id) => document.getElementById(id);
const tabId = Number(new URLSearchParams(location.search).get("tab"));
const currentTab = async () =>
  tabId ? chrome.tabs.get(tabId) : (await chrome.tabs.query({ active: true, currentWindow: true }))[0];
const say = (text) => { $("status").textContent = text; };
const LABELS = { Images: "Image", Videos: "Video", Audio: "Audio", Documents: "Document", Archives: "Archive", "Other/Unknown": "Other" };
const DEFAULTS = { mode: "ask", ignore: [], allow: [], hidden: [], network: true, page: true, overlay: true, token: "" };
const picked = new Map();
let items = [], filter = null, tab;

const element = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const size = (n) => (n ? (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.ceil(n / 1024)} KB`) : "size unknown");
const nameOf = (i) => i.title ?? i.filename ?? (i.url.split("?")[0].split("/").pop() || i.url);
const details = (i) => [i.height ? `${i.width}x${i.height}` : null,
  i.duration ? `${Math.floor(i.duration / 60)}:${String(i.duration % 60).padStart(2, "0")}` : null].filter(Boolean);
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
    const meta = element("div", { className: "meta", textContent: [...details(i), size(i.size), i.mime ?? LABELS[i.category], new URL(i.url).hostname].join(" · ") });
    const thumb = i.thumbnail ? [element("img", { src: i.thumbnail, alt: "", width: 64, height: 36, referrerPolicy: "no-referrer" })] : [];
    return element("label", { className: "row", title: i.url }, box, ...thumb, element("span", {}, element("div", { textContent: nameOf(i) }), meta));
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
  const state = await chrome.runtime.sendMessage({ type: "status" }).catch(() => "offline");
  const text = { connected: "Connected", unpaired: "Not paired: fix", offline: "Disconnected: open Nexus" };
  $("connection").textContent = text[state] ?? text.offline;
  $("connection").classList.toggle("ok", state === "connected");
  $("token").value = (await chrome.storage.local.get({ token: "" })).token;
}

async function showHistory() {
  const { history = [] } = await chrome.storage.local.get("history");
  $("past").replaceChildren(...history.slice(-50).reverse().map((h) => element("div", { className: "row" },
    element("span", {}, element("a", { textContent: h.name, href: h.page, target: "_blank" }),
      element("div", { className: "meta", textContent: `${LABELS[h.category]} · ${new URL(h.page).hostname} · ${new Date(h.at).toLocaleString()}` })))));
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
  $("allow").value = s.allow.join("\n");
  showHistory();
  $("clear").onclick = () => chrome.storage.local.set({ history: [] }).then(showHistory);
  $("types").replaceChildren(...NexusClassify.GROUPS.map((group) => {
    const box = element("input", { type: "checkbox", checked: !s.hidden.includes(group), value: group });
    box.onchange = () => chrome.storage.local.set({ hidden: [...$("types").querySelectorAll("input")].filter((b) => !b.checked).map((b) => b.value) });
    return element("label", {}, box, `${LABELS[group]} `);
  }));
  $("mode").onchange = () => chrome.storage.local.set({ mode: $("mode").value });
  for (const key of ["page", "network", "overlay"]) $(key).onchange = () => chrome.storage.local.set({ [key]: $(key).checked });
  for (const key of ["ignore", "allow"]) $(key).onchange = () => chrome.storage.local.set({
    [key]: $(key).value.split(/[\s,]+/).map((d) => d.toLowerCase().replace(/^https?:\/\/|\/.*$/g, "")).filter(Boolean),
  });
  $("token").onchange = async () => { await chrome.storage.local.set({ token: $("token").value.trim() }); connection(); };
  tab = await currentTab();
  connection();
  load(!!tabId);
})();
