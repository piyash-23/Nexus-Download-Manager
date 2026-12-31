// "Download with Nexus" pill over visible videos. Lives in a closed shadow root.
(() => {
  const MIN_W = 200, MIN_H = 120, MAX_SHOWN = 3;
  const entries = new Map(); // video -> { button, visible, dismissed }
  let enabled = false, host, root, frame, timer, page = location.href;

  const resize = new ResizeObserver(() => place());
  const intersect = new IntersectionObserver((list) => {
    for (const e of list) { const entry = entries.get(e.target); if (entry) entry.visible = e.isIntersecting; }
    place();
  }, { threshold: 0.25 });
  const mutations = new MutationObserver(() => { timer ??= setTimeout(discover, 800); });

  function layer() {
    if (host?.isConnected) return root;
    host = document.createElement("div");
    root = host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    style.textContent = `div{position:fixed;z-index:2147483647;display:flex;font:12px system-ui,sans-serif;
      background:#191f29;border:1px solid #3d8bfd;border-radius:999px;overflow:hidden;opacity:.9}
      button{all:unset;cursor:pointer;color:#e6ebf2;padding:5px 10px}button:focus-visible{outline:2px solid #3d8bfd}
      [hidden]{display:none}`;
    root.append(style);
    document.documentElement.append(host);
    for (const entry of entries.values()) root.append(entry.box);
    return root;
  }

  function attach(video) {
    const box = document.createElement("div");
    const send = document.createElement("button");
    const close = document.createElement("button");
    send.textContent = "Download with Nexus";
    close.textContent = "×";
    close.title = "Hide";
    box.hidden = true;
    box.append(send, close);
    const entry = { box, visible: false, dismissed: false };
    close.onclick = (e) => { if (e.isTrusted) { entry.dismissed = true; place(); } };
    send.onclick = async (e) => {
      if (!e.isTrusted) return; // page scripts cannot trigger a download
      send.textContent = "Sending";
      const title = video.title || video.getAttribute("aria-label")
        || document.querySelector('meta[property="og:title"]')?.content || document.title;
      const result = await chrome.runtime.sendMessage({ type: "overlaySend", src: video.currentSrc, title })
        .catch(() => "Reload the page");
      send.textContent = result === "Sent" ? "Sent to Nexus" : result;
      setTimeout(() => { send.textContent = "Download with Nexus"; }, 4000);
    };
    entries.set(video, entry);
    layer().append(box);
    resize.observe(video);
    intersect.observe(video);
  }

  function detach(video) {
    entries.get(video)?.box.remove();
    entries.delete(video);
    resize.unobserve(video);
    intersect.unobserve(video);
  }

  function place() {
    frame ??= requestAnimationFrame(() => {
      frame = undefined;
      let shown = 0;
      for (const [video, entry] of entries) {
        const r = video.getBoundingClientRect();
        const show = enabled && !document.fullscreenElement && entry.visible && !entry.dismissed
          && shown < MAX_SHOWN && r.width >= MIN_W && r.height >= MIN_H && !!video.currentSrc
          && video.checkVisibility?.({ opacityProperty: true, visibilityProperty: true }) !== false;
        entry.box.hidden = !show;
        if (!show) continue;
        shown++;
        // Top right, inside the video and the viewport; player controls sit at the bottom.
        entry.box.style.top = `${Math.max(4, r.top + 8)}px`;
        entry.box.style.left = `${Math.max(4, Math.min(r.right, innerWidth) - entry.box.offsetWidth - 8)}px`;
      }
    });
  }

  function discover() {
    timer = undefined;
    if (!enabled) return;
    if (page !== location.href) { // single-page route change
      page = location.href;
      for (const video of [...entries.keys()]) detach(video);
    }
    for (const video of [...entries.keys()]) if (!video.isConnected) detach(video);
    for (const video of document.getElementsByTagName("video")) {
      if (entries.size >= 20) break;
      if (!entries.has(video)) attach(video);
    }
    place();
  }

  function stop() {
    enabled = false;
    clearTimeout(timer);
    timer = undefined;
    mutations.disconnect();
    for (const video of [...entries.keys()]) detach(video);
    host?.remove();
  }

  async function configure() {
    const config = await chrome.runtime.sendMessage({ type: "overlayConfig" }).catch(() => null);
    stop();
    if (!config?.enabled) return;
    enabled = true;
    mutations.observe(document.documentElement, { childList: true, subtree: true });
    discover();
  }

  addEventListener("scroll", place, { capture: true, passive: true });
  addEventListener("resize", place, { passive: true });
  addEventListener("fullscreenchange", place);
  addEventListener("loadedmetadata", () => { timer ??= setTimeout(discover, 300); }, true);
  chrome.runtime.onMessage.addListener((msg) => { if (msg.type === "mode") configure(); });
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", configure, { once: true });
  else configure();
})();
