const token = document.getElementById("token");
const status = document.getElementById("status");

chrome.storage.local.get("token").then((s) => { token.value = s.token ?? ""; });
token.addEventListener("input", () => chrome.storage.local.set({ token: token.value.trim() }));

document.getElementById("send").addEventListener("click", async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  status.textContent = await chrome.runtime.sendMessage({ url: tab.url });
});
