// ================= 1. 微信读书宽度调节 =================
function register_css() {
  if (document.getElementById("wenda-reader-style")) {
    return;
  }
  const oStyle = document.createElement("style");
  oStyle.id = "wenda-reader-style";
  oStyle.textContent = `
        :root {
            --wendaread-width: 70%;
        }

        html.wenda-reader-mode .readerContent {
            width: calc(100vw - 15px) !important;
            max-width: calc(100vw - 15px) !important;
            min-height: 100vh !important;
            margin: 0 !important;
            overflow-x: hidden !important;
        }

        html.wenda-reader-mode .app_content {
            width: var(--wendaread-width) !important;
            max-width: var(--wendaread-width) !important;
            margin-left: auto !important;
            margin-right: auto !important;
            min-height: 100vh !important;
            overflow-x: hidden !important;
        }

        html.wenda-reader-mode .readerTopBar {
            max-width: var(--wendaread-width) !important;
        }

        html.wenda-reader-mode .readerControls {
            left: auto !important;
            right: 0 !important;
        }
    `;
  (document.head || document.documentElement).appendChild(oStyle);
}

function update_wenda_style(mode) {
  register_css();
  if (!mode) {
    mode = "default";
  }

  const root = document.documentElement;
  const hasClass = root.classList.contains("wenda-reader-mode");
  const currentWidth = root.style.getPropertyValue("--wendaread-width");

  if (mode === "default") {
    if (!hasClass) return;
    root.classList.remove("wenda-reader-mode");
  } else {
    if (hasClass && currentWidth === mode) return;
    root.style.setProperty("--wendaread-width", mode);
    root.classList.add("wenda-reader-mode");
  }
  window.dispatchEvent(new Event("resize"));
}

// ================= 2. 滚动位置自动防抖记录与恢复 =================
(function () {
  const SCROLL_TITLE_PREFIX = "__WENDA_SCROLL__:";
  window.__wendaLastScrollEl = null;

  let activeRestoreTimer = null;
  let scrollReportTimer = null;
  let isRestoringScroll = false;
  let savedCleanTitle = "";
  let hasScrolledAwayFromTop = false;
  let lastTrackedUrl = window.location.href;

  // 判断当前页面是否需要记录滚动进度（排除空白页、微信读书及设置页）
  function shouldTrackScroll() {
    const href = (window.location.href || "").toLowerCase();
    if (!href || href === "about:blank") return false;
    if (href.includes("https://qq.com")) return false;
    if (href.endsWith("/setting")) return false;
    return true;
  }

  function isScrollableElement(el) {
    if (!el || el.nodeType !== 1) return false;
    if (el.scrollHeight <= el.clientHeight + 5) return false;
    const style = window.getComputedStyle(el);
    return style.overflowY === "auto" || style.overflowY === "scroll";
  }

  // 提取安全转义后的 CSS 选择器
  window.__wendaGetSelector = function (el) {
    if (!el || el === document.body || el === document.documentElement) return "";
    if (el.id) return "#" + CSS.escape(el.id);
    if (el.className && typeof el.className === "string") {
      const classes = el.className.trim().split(/\s+/).filter(Boolean);
      if (classes.length > 0) {
        return "." + classes.map((c) => CSS.escape(c)).join(".");
      }
    }
    return el.tagName ? el.tagName.toLowerCase() : "";
  };

  // 获取当前页面滚动状态
  window.__wendaGetScrollState = function () {
    const el = window.__wendaLastScrollEl;
    if (el && document.contains(el) && el.scrollTop > 0) {
      return {
        top: el.scrollTop,
        selector: window.__wendaGetSelector(el),
      };
    }
    const winTop =
      window.scrollY ||
      document.documentElement.scrollTop ||
      (document.body ? document.body.scrollTop : 0) ||
      0;
    return {
      top: winTop,
      selector: "",
    };
  };

  // 立即向 Rust 后端上报当前滚动进度（供前端防抖和后端主动采集共用）
  window.__wendaReportScroll = function () {
    if (!shouldTrackScroll()) return;
    const state = window.__wendaGetScrollState();
    const curTitle = document.title;
    // 缓存非临时前缀的真实标题，避免 50ms 内连续触发时还原成空标题
    if (curTitle && !curTitle.startsWith(SCROLL_TITLE_PREFIX)) {
      savedCleanTitle = curTitle;
    }
    const tempTitle = SCROLL_TITLE_PREFIX + JSON.stringify(state);
    document.title = tempTitle;
    setTimeout(() => {
      // 仅当标题仍是自己设置的临时标记时才还原，避免覆盖页面动态更新的新标题
      if (document.title === tempTitle && savedCleanTitle) {
        document.title = savedCleanTitle;
      }
    }, 50);
  };

  window.addEventListener(
    "scroll",
    (e) => {
      const target = e.target;
      if (
        target &&
        target !== document &&
        target !== document.documentElement &&
        target !== document.body
      ) {
        if (isScrollableElement(target)) {
          window.__wendaLastScrollEl = target;
        }
      } else {
        window.__wendaLastScrollEl = null;
      }

      // 自动恢复滚动条期间不触发防抖上报
      if (isRestoringScroll || !shouldTrackScroll()) return;

      const curState = window.__wendaGetScrollState();
      if (curState.top > 0) {
        hasScrolledAwayFromTop = true;
      }
      // 从未离开过顶部且当前仍为 0 时不上报，避免无意义写盘
      if (!hasScrolledAwayFromTop && curState.top === 0) return;

      clearTimeout(scrollReportTimer);
      scrollReportTimer = setTimeout(() => {
        window.__wendaReportScroll();
      }, 800);
    },
    { capture: true, passive: true }
  );

  // 页面卸载或 SPA 路由切换前清理状态，防止新页面收到旧页面的延迟上报
  const resetPageScrollState = () => {
    if (window.location.href === lastTrackedUrl) return;
    lastTrackedUrl = window.location.href;
    clearTimeout(scrollReportTimer);
    scrollReportTimer = null;
    hasScrolledAwayFromTop = false;
    savedCleanTitle = "";
    window.__wendaLastScrollEl = null;
  };

  window.addEventListener("beforeunload", () => {
    clearTimeout(scrollReportTimer);
  });
  window.addEventListener("hashchange", resetPageScrollState);
  window.addEventListener("popstate", resetPageScrollState);

  const origPushState = history.pushState;
  history.pushState = function (...args) {
    const ret = origPushState.apply(this, args);
    resetPageScrollState();
    return ret;
  };
  const origReplaceState = history.replaceState;
  history.replaceState = function (...args) {
    const ret = origReplaceState.apply(this, args);
    resetPageScrollState();
    return ret;
  };

  // 用户手动滚动或触摸时，立即取消正在进行的自动恢复轮询
  const cancelRestore = () => {
    if (activeRestoreTimer) {
      clearInterval(activeRestoreTimer);
      activeRestoreTimer = null;
    }
    isRestoringScroll = false;
  };
  window.addEventListener("wheel", cancelRestore, { capture: true, passive: true });
  window.addEventListener("touchstart", cancelRestore, { capture: true, passive: true });

  // 恢复滚动位置（支持异步内容撑开重试）
  window.wenda_restore_scroll = function (targetTop, selector) {
    if (typeof targetTop !== "number" || targetTop <= 0) return;

    cancelRestore();
    isRestoringScroll = true;
    hasScrolledAwayFromTop = true;
    let attempts = 0;
    const maxAttempts = 20; // 最多轮询 20 次（约 4 秒）

    activeRestoreTimer = setInterval(() => {
      attempts++;
      let targetEl = null;
      let maxScroll = 0;

      if (selector) {
        try {
          targetEl = document.querySelector(selector);
        } catch (_) {
          targetEl = null;
        }
        if (targetEl) {
          maxScroll = targetEl.scrollHeight - targetEl.clientHeight;
        }
      } else {
        targetEl = window;
        const bodyH = document.body ? document.body.scrollHeight : 0;
        const docH = document.documentElement ? document.documentElement.scrollHeight : 0;
        maxScroll = Math.max(bodyH, docH) - window.innerHeight;
      }

      if (targetEl && (maxScroll >= targetTop - 10 || attempts >= maxAttempts)) {
        if (selector) {
          targetEl.scrollTop = targetTop;
          window.__wendaLastScrollEl = targetEl;
        } else {
          window.scrollTo({ top: targetTop, behavior: "instant" });
        }
        // 延迟 100ms 解除恢复锁定，避开最后一次 scrollTo 触发的异步 scroll 事件
        setTimeout(cancelRestore, 100);
      }
    }, 200);
  };
})();
