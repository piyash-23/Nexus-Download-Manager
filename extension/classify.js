// Pure helpers: URL normalization and category detection.
const NexusClassify = (() => {
  const GROUPS = {
    Images: "jpg jpeg png gif webp avif bmp svg tif tiff ico heic",
    Videos: "mp4 mkv webm mov avi m4v flv wmv 3gp mpg mpeg",
    Audio: "mp3 m4a aac flac ogg opus wav wma",
    Documents: "pdf doc docx xls xlsx ppt pptx txt csv rtf odt ods odp epub",
    Archives: "zip 7z rar gz tgz xz bz2 tar zst",
    "Other/Unknown": "exe msi dmg pkg apk deb rpm iso img bin appimage torrent",
  };
  const BY_EXT = new Map(Object.entries(GROUPS).flatMap(([g, list]) => list.split(" ").map((e) => [e, g])));
  const PAGE = /^(html?|xhtml|php|aspx?|jsp|cgi)$/;
  const TRACKING = /^(utm_\w+|fbclid|gclid|msclkid)$/i;

  function parse(value, base) {
    try {
      const url = new URL(value.trim(), base);
      return /^https?:$/.test(url.protocol) ? url : null;
    } catch { return null; }
  }

  /** Comparison key only. The original URL is what gets downloaded. */
  function key(url) {
    const u = new URL(url.href);
    u.hash = "";
    for (const name of [...u.searchParams.keys()]) if (TRACKING.test(name)) u.searchParams.delete(name);
    u.searchParams.sort();
    return u.href;
  }

  const extension = (name) => /\.([a-z0-9]{1,8})$/i.exec(name)?.[1].toLowerCase() ?? "";

  /** Returns a category, or null when the URL should not be listed. */
  function category(url, { filename = "", hint = null, download = false } = {}) {
    const names = [filename, url.pathname, ...["filename", "file", "name"].map((p) => url.searchParams.get(p) ?? "")];
    for (const name of names) {
      const group = BY_EXT.get(extension(name));
      if (group) return group;
    }
    if (hint) return hint;
    if (download) return "Other/Unknown";
    return null;
  }

  return { GROUPS: Object.keys(GROUPS), parse, key, category, isPage: (u) => PAGE.test(extension(u.pathname)) };
})();
