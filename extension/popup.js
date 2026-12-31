const $ = (id) => document.getElementById(id);
const tabId = Number(new URLSearchParams(location.search).get("tab"));
const currentTab = async () =>
  tabId ? chrome.tabs.get(tabId) : (await chrome.tabs.query({ active: true, currentWindow: true }))[0];
const send = async (item) => { $("status").textContent = await chrome.runtime.sendMessage({ type: "send", item }); };

chrome.storage.local.get("token").then((s) => { $("token").value = s.token ?? ""; });
$("token").addEventListener("input", () => chrome.storage.local.set({ token: $("token").value.trim() }));

$("send").addEventListener("click", async () => {
  const tab = await currentTab();
  send({ url: tab.url, kind: "page", referrer: tab.url });
});

async function scan() {
  const tab = await currentTab();
  const items = await chrome.tabs.sendMessage(tab.id, { type: "scan" }, { frameId: 0 }).catch(() => null);
  $("status").textContent = !items ? "Reload the page, then scan again" : `${items.length} file(s) found`;
  $("list").replaceChildren(...(items ?? []).map((item) => {
    const button = document.createElement("button");
    button.textContent = item.filename ?? item.url.split("/").pop();
    button.title = item.url;
    button.onclick = () => send({ url: item.url, kind: "file", referrer: tab.url, filename: item.filename });
    return button;
  }));
}
$("scan").addEventListener("click", scan);
if (tabId) scan();
