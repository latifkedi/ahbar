/* Ahbar Service Worker — offline reading without stale code.
   VERSION is rewritten by the Rust emitter (crates/engine/src/emit.rs) with a content hash of
   app.js + style.css + boot.js + manifest.json, so every code change ships a new cache and
   activate() deletes the previous ones.
   - HTML and JSON: network-first (4 s timeout) → cached copy when offline.
   - JS / CSS / manifest: stale-while-revalidate (index.html also pins them with ?v=<hash>).
   - Fonts / icons: cache-first (immutable).
   - Cross-origin requests are never intercepted. */
const VERSION = "533cc7266f7f";
const STATIC_CACHE = "ahbar-static-" + VERSION;
const DATA_CACHE = "ahbar-data-v2";
const KEEP = [STATIC_CACHE, DATA_CACHE];
const PRECACHE = [
  "./",
  "index.html",
  "style.css",
  "boot.js",
  "app.js",
  "manifest.json",
  "fonts/serif-400.woff2",
  "fonts/serif-600.woff2",
  "icons/icon-192.svg",
  "icons/icon-512.svg"
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(STATIC_CACHE)
      .then((cache) =>
        Promise.all(
          PRECACHE.map((u) =>
            cache.add(new Request(u, { cache: "reload" })).catch(() => undefined)
          )
        )
      )
      .then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k.indexOf("ahbar-") === 0 && KEEP.indexOf(k) === -1)
            .map((k) => caches.delete(k))
        )
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("message", (event) => {
  if (event.data === "skipWaiting") self.skipWaiting();
});

function put(cacheName, req, res) {
  if (res && res.ok && res.type === "basic") {
    const copy = res.clone();
    caches.open(cacheName).then((c) => c.put(req, copy)).catch(() => undefined);
  }
  return res;
}

function withTimeout(promise, ms) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("timeout")), ms);
    promise.then(
      (v) => {
        clearTimeout(t);
        resolve(v);
      },
      (e) => {
        clearTimeout(t);
        reject(e);
      }
    );
  });
}

function networkFirst(req, cacheName, isNav) {
  return withTimeout(fetch(req), 4000)
    .then((res) => put(cacheName, req, res))
    .catch(() =>
      caches.match(req).then((hit) => {
        if (hit) return hit;
        if (isNav) {
          return caches
            .match("index.html", { ignoreSearch: true })
            .then((h) => h || caches.match("./"));
        }
        return caches.match(req, { ignoreSearch: true }).then(
          (h) => h || new Response("", { status: 504, statusText: "offline" })
        );
      })
    );
}

function staleWhileRevalidate(event, req) {
  return caches.match(req).then((hit) => {
    const refresh = fetch(req)
      .then((res) => put(STATIC_CACHE, req, res))
      .catch(() => undefined);
    if (hit) {
      event.waitUntil(refresh);
      return hit;
    }
    return refresh.then(
      (res) => res || caches.match(req, { ignoreSearch: true }).then(
        (h) => h || new Response("", { status: 504, statusText: "offline" })
      )
    );
  });
}

function cacheFirst(req) {
  return caches.match(req).then(
    (hit) => hit || fetch(req).then((res) => put(STATIC_CACHE, req, res))
  );
}

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  const p = url.pathname;

  if (req.mode === "navigate" || p.endsWith("/") || p.endsWith(".html")) {
    event.respondWith(networkFirst(req, STATIC_CACHE, req.mode === "navigate"));
  } else if (p.endsWith(".json") || p.endsWith(".xml")) {
    event.respondWith(networkFirst(req, DATA_CACHE, false));
  } else if (p.endsWith(".js") || p.endsWith(".css") || p.endsWith(".webmanifest")) {
    event.respondWith(staleWhileRevalidate(event, req));
  } else if (/\.(woff2|svg|png|ico)$/.test(p)) {
    event.respondWith(cacheFirst(req));
  }
});
