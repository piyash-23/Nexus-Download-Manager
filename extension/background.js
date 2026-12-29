async function send(url, referrer) {
  const { token = "" } = await chrome.storage.local.get("token");
  try {
    const res = await fetch("http://127.0.0.1:48921/add", {
      method: "POST",
      headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
      body: JSON.stringify({ url, referrer, filename: null }),
    });
    if (res.status === 401) return "Wrong token. Copy it from Nexus Settings.";
    return res.ok ? "Sent" : `Rejected (${res.status})`;
  } catch {
    return "Nexus Downloader is not running";
  }
}

async function report(result) {
  await chrome.action.setBadgeText({ text: result === "Sent" ? "OK" : "!" });
  setTimeout(() => chrome.action.setBadgeText({ text: "" }), 3000);
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "nexus", title: "Download with Nexus", contexts: ["link", "video", "audio", "page"],
  });
});

chrome.contextMenus.onClicked.addListener((info) => {
  // blob: and data: media cannot be fetched outside the page, so send the page.
  const url = [info.linkUrl, info.srcUrl].find((u) => u?.startsWith("http")) ?? info.pageUrl;
  send(url, info.pageUrl).then(report);
});

chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
  send(msg.url, msg.url).then(reply);
  return true;
});
