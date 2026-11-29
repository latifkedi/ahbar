/* Ahbar boot — runs in <head> before first paint.
   1. Applies the saved theme immediately (no white flash for dark-mode readers).
   2. Adds html.pending when a filtered URL is opened (?area=, ?item=, ?q=, ?cmp=, ?s=),
      so the pre-rendered front page is replaced by a skeleton until app.js renders.
   3. Resolves the reader's language (?lang= → localStorage → navigator.language) and
      pre-fetches only that language's *lite* payload (no Layer-2 detail; ~⅓ of the full
      JSON). app.js loads the full payload lazily (detail, compare, export, search). */
(function () {
  var d = document,
    s = d.currentScript,
    B = (window.__boot = { done: false, lang: "tr", issuePromise: null, lite: true });

  function pref(k) {
    try {
      return localStorage.getItem(k);
    } catch (_) {
      return null;
    }
  }

  var th = pref("ahbar.theme.v2") || pref("theme");
  if (th === "dark" || th === "light") {
    d.documentElement.setAttribute("data-theme", th);
  }

  try {
    if (/[?&](?!lang=)[a-z]+=/.test(location.search)) {
      d.documentElement.classList.add("pending");
    }
  } catch (_) {}

  var lang = null;
  try {
    lang = new URLSearchParams(location.search).get("lang");
  } catch (_) {}
  if (lang !== "tr" && lang !== "en") lang = pref("ahbar.lang.v2") || pref("lang");
  if (lang !== "tr" && lang !== "en") {
    lang = (navigator.language || "").toLowerCase().indexOf("tr") === 0 ? "tr" : "en";
  }
  B.lang = lang;
  d.documentElement.lang = lang;

  function getJson(url) {
    return fetch(url, { cache: "no-cache" }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    });
  }

  var hasIssueParam = false;
  try {
    hasIssueParam = new URLSearchParams(location.search).has("issue");
  } catch (_) {}

  var src = s && s.getAttribute("data-" + lang);
  if (src && !hasIssueParam && typeof window.fetch === "function") {
    var full = src.replace(/\.lite\.json$/, ".json");
    B.issuePromise = getJson(src)
      .then(function (j) {
        B.lite = true;
        return j;
      })
      .catch(function () {
        B.lite = false;
        return getJson(full);
      })
      .catch(function () {
        return null;
      });
  }

  if ("serviceWorker" in navigator && location.protocol !== "file:") {
    window.addEventListener("load", function () {
      navigator.serviceWorker.register("sw.js").catch(function () {});
    });
  }
})();
