const $ = (id) => document.getElementById(id);
const tabId = Number(new URLSearchParams(location.search).get("tab"));
const currentTab = async () =>
  tabId ? chrome.tabs.get(tabId) : (await chrome.tabs.query({ active: true, currentWindow: true }))[0];
const picked = new Set();
const say = (text) => { $("status").textContent = text; };

function update() {
  $("selected").disabled = !picked.size || picked.size > 20;
  $("selected").textContent = picked.size > 20 ? `${picked.size} selected (20 max)` : `Send selected (${picked.size})`;
}

function checkbox(text, title, onChange) {
  const label = document.createElement("label");
  const box = document.createElement("input");
  box.type = "checkbox";
  box.onchange = () => { onChange(box.checked); update(); };
  label.title = title;
  label.append(box, text);
  return label;
}

function render(items, referrer) {
  picked.clear();
  $("list").replaceChildren(...NexusClassify.GROUPS.flatMap((group) => {
    const found = items.filter((i) => i.category === group);
    if (!found.length) return [];
    const rows = found.map((i) => {
      const item = { url: i.url, kind: "file", referrer, filename: i.filename };
      const name = i.filename ?? (i.url.split("?")[0].split("/").pop() || i.url);
      return checkbox(name, i.url, (on) => (on ? picked.add(item) : picked.delete(item)));
    });
    const all = checkbox("Select all", group, (on) => rows.forEach((row) => {
      const box = row.querySelector("input");
      if (box.checked !== on) box.click();
    }));
    const details = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = `${group} (${found.length})`;
    details.append(summary, all, ...rows);
    return [details];
  }));
  update();
}

async function scan() {
  const tab = await currentTab();
  const result = await chrome.tabs.sendMessage(tab.id, { type: "scan" }, { frameId: 0 }).catch(() => null);
  if (!result) return say("Cannot scan. Reload the page and try again");
  const notes = [`${result.items.length} item(s)`];
  if (result.streams) notes.push("streams skipped");
  if (result.truncated) notes.push("list limited to 1000");
  say(notes.join(", "));
  render(result.items, tab.url);
}

chrome.storage.local.get("token").then((s) => { $("token").value = s.token ?? ""; });
$("token").addEventListener("input", () => chrome.storage.local.set({ token: $("token").value.trim() }));
$("send").addEventListener("click", async () => {
  const tab = await currentTab();
  say(await chrome.runtime.sendMessage({ type: "send", item: { url: tab.url, kind: "page", referrer: tab.url } }));
});
$("selected").addEventListener("click", async () => {
  say("Sending. Confirm each one in Nexus");
  say(await chrome.runtime.sendMessage({ type: "sendMany", items: [...picked] }));
});
$("scan").addEventListener("click", scan);
if (tabId) scan();

chrome.storage.local.get({ mode: "ask", ignore: [] }).then((s) => {
  $("mode").value = s.mode;
  $("ignore").value = s.ignore.join("\n");
});
$("mode").addEventListener("change", () => chrome.storage.local.set({ mode: $("mode").value }));
$("ignore").addEventListener("change", () => {
  const ignore = $("ignore").value.split(/[\s,]+/).map((d) => d.toLowerCase().replace(/^https?:\/\/|\/.*$/g, "")).filter(Boolean);
  chrome.storage.local.set({ ignore });
});
$("detected").addEventListener("click", async () => {
  const tab = await currentTab();
  const { tabs = {} } = await chrome.storage.session.get("tabs");
  // Only GET requests can be repeated by the app.
  const items = (tabs[tab.id] ?? []).filter((e) => (e.method ?? "GET") === "GET");
  say($("mode").value === "off" ? "Capture is off" : `${items.length} detected`);
  render(items, tab.url);
});
