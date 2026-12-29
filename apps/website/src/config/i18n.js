const REPO = "nonoroazoro/nanika";
const LATEST_RELEASE_API = `https://api.github.com/repos/${REPO}/releases/latest`;
const RELEASES_LIST_API = `https://api.github.com/repos/${REPO}/releases?per_page=5`;

export const LATEST_RELEASE_URL = `https://github.com/${REPO}/releases/latest`;
export const GITHUB_URL = `https://github.com/${REPO}`;

export const MANA_COST = { perf: 0, clip: 10, ai: 12, apps: 20 };
export const FINISHER_COST = { clip: 16, ai: 18 };
export const ITEM_TINT = { ai: "#ffb474", apps: "#c5a5ff", clip: "#80dfff", perf: "#83f3db" };

const LANG_KEY = "nanika-site-lang";
export const SYSTEM_FONT =
  '"SF Pro Display", "Segoe UI", "PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", system-ui, -apple-system, sans-serif';

const I18N = {
  "zh-Hans": {
    docTitle: "Nanika ナニカ",
    langCharm: "EN",
    dlMac: "下载 macOS · Apple Silicon",
    dlWin: "下载 Windows · x64",
    moreDownloads: "更多版本下载",
    sats: {
      ai: {
        label: "日冕 · 初航之火",
        slot: "传说法杖",
        skill: "双星燎原",
        lore: ["杖首嵌着从废弃星舰上拆下的点火芯。", "杖柄上歪歪扭扭地刻着四个名字。"],
        flavor: "「等雪停了，我们就去看海。」"
      },
      apps: {
        label: "虚匣 · 彼岸来信",
        slot: "传说奇物",
        skill: "虚空折跃",
        lore: ["留在故乡的空匣，连着星海的另一端。", "多年后，匣中多了一枚湿漉漉的贝壳。"],
        flavor: "「我们都猜错了。海是第五种蓝。」"
      },
      clip: {
        label: "霜典 · 雪原航志",
        slot: "传说法典",
        skill: "霜华连矢",
        lore: ["结着霜的航海日志，扉页画着一片海。", "四个孩子谁也没见过海，便涂了四种蓝。"],
        flavor: "「听说，雪一落进去就不见了。」"
      },
      perf: {
        label: "月刃 · 天之隙",
        slot: "传说灵刃",
        skill: "次元斩",
        lore: ["以月光淬过的银剑，能斩开虚空。", "启航那夜，雪原上空的群星裂作两半。"],
        flavor: "「雪还没停呢。」「那就不等了。」"
      }
    }
  },
  en: {
    docTitle: "Nanika ナニカ",
    langCharm: "中",
    dlMac: "macOS · Apple Silicon",
    dlWin: "Windows · x64",
    moreDownloads: "Download other versions",
    sats: {
      ai: {
        label: "Solaris · First Light",
        slot: "Legendary Staff",
        skill: "Twin Flares",
        lore: ["A starship’s salvaged igniter tips this staff.", "Four names run crookedly down the shaft."],
        flavor: "“When the snow stops, we’ll go see the sea.”"
      },
      apps: {
        label: "Voidbox · Far Shore",
        slot: "Legendary Relic",
        skill: "Riftwalk",
        lore: ["A box left at home opens light-years away.", "Years later, a seashell lay inside, still wet."],
        flavor: "“We were all wrong. It’s a fifth shade of blue.”"
      },
      clip: {
        label: "Rime · A Winter Log",
        slot: "Legendary Codex",
        skill: "Frost Volley",
        lore: ["Four children drew the sea in this frosted log.", "None had seen it. Each chose a different blue."],
        flavor: "“They say it swallows snowflakes whole.”"
      },
      perf: {
        label: "Moonblade · Skycleft",
        slot: "Legendary Blade",
        skill: "Dimension Slash",
        lore: ["A silver blade quenched in moonlight.", "The night they sailed, it split the stars in two."],
        flavor: "“It’s still snowing.”  “Then we go anyway.”"
      }
    }
  }
};

export const appState = {
  os: _detectOS(),
  lang: _getLang(),
  macUrl: LATEST_RELEASE_URL,
  winUrl: LATEST_RELEASE_URL,
  version: "",
  selectedSat: null
};

/**
 * Return the active locale dictionary for {@link appState.lang}.
 */
export function t() {
  return I18N[appState.lang] || I18N["zh-Hans"];
}

/**
 * Return the primary download button label for the detected host OS.
 */
export function downloadLabel() {
  if (appState.os) return appState.os === "win" ? t().dlWin : t().dlMac;
  return appState.lang === "en" ? "Choose a download" : "选择下载版本";
}

/**
 * Fetch the latest published GitHub Release assets and invoke `onUpdated` when resolved.
 * @param onUpdated Callback fired once download URLs and version tag are hydrated.
 */
export function hydrateLatestRelease(onUpdated) {
  (async () => {
    try {
      let res = await fetch(LATEST_RELEASE_API, { headers: { Accept: "application/vnd.github+json" } });
      let rel = null;
      if (res.ok) {
        rel = await res.json();
      } else if (res.status === 404) {
        res = await fetch(RELEASES_LIST_API, { headers: { Accept: "application/vnd.github+json" } });
        if (res.ok) {
          const list = await res.json();
          if (Array.isArray(list)) rel = list.find((r) => r && !r.draft) || null;
        }
      }
      if (!rel) return;
      const assets = Array.isArray(rel.assets) ? rel.assets : [];
      const prefix = `${GITHUB_URL}/releases/download/`;
      for (const asset of assets) {
        const url = asset?.browser_download_url;
        if (typeof url !== "string" || !url.startsWith(prefix)) continue;
        if (/^Nanika-.+-macos-arm64\.dmg$/i.test(asset.name)) appState.macUrl = url;
        if (/^Nanika-.+-windows-x64\.zip$/i.test(asset.name)) appState.winUrl = url;
      }
      if (rel.tag_name) appState.version = rel.tag_name;
      onUpdated();
    } catch {
      // Keep the releases URL when GitHub is unavailable.
    }
  })();
}

/**
 * Toggle between Simplified Chinese and English, persisting in `localStorage`.
 */
export function toggleLanguage() {
  appState.lang = appState.lang === "zh-Hans" ? "en" : "zh-Hans";
  try {
    localStorage.setItem(LANG_KEY, appState.lang);
  } catch {
    // The preference still applies to this page when storage is disabled.
  }
  document.documentElement.lang = appState.lang;
}

function _detectOS() {
  const ua = navigator.userAgent;
  if (/Windows NT/i.test(ua)) return "win";
  if (/Macintosh/i.test(ua) && navigator.maxTouchPoints < 2) return "mac";
  return null;
}

function _getLang() {
  return document.documentElement.lang === "en" ? "en" : "zh-Hans";
}
