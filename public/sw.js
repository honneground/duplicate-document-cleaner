// Every app of the family is served from the same origin and therefore shares one CacheStorage.
const APP = "duplicate-document-cleaner";
const CACHE_NAME = `${APP}-v2`;
/** Names used by earlier versions, some of them by several apps at once. */
const LEGACY_CACHES = ["dic-pwa-v1", "dfc-pwa-v1"];
const PRECACHE_URLS = [
  "./",
  "./manifest.webmanifest",
  "./icons/icon-192.png",
  "./icons/icon-512.png",
  "./icons/icon-maskable-512.png",
];

const absolute = (path) => new URL(path, self.registration.scope).href;
const isHashedAsset = (url) => url.startsWith(absolute("./assets/"));

/** Store a page together with the hashed scripts and styles it needs to start offline. */
async function cachePage(cache, response) {
  const html = await response.clone().text();
  const assets = [...html.matchAll(/(?:src|href)="(\.\/assets\/[^"]+)"/g)].map((m) => absolute(m[1]));
  const cached = new Set((await cache.keys()).map((req) => req.url));
  await cache.addAll(assets.filter((url) => !cached.has(url)));
  await cache.put(absolute("./index.html"), response);
  if (assets.length > 0) {
    const outdated = [...cached].filter((url) => isHashedAsset(url) && !assets.includes(url));
    await Promise.all(outdated.map((url) => cache.delete(url)));
  }
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(CACHE_NAME);
      await cache.addAll(PRECACHE_URLS);
      const page = await fetch(absolute("./index.html"));
      if (!page.ok) throw new Error("Could not load the app page");
      await cachePage(cache, page);
      await self.skipWaiting();
    })()
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (name.startsWith(`${APP}-v`) && name !== CACHE_NAME) await caches.delete(name);
        if (!LEGACY_CACHES.includes(name)) continue;
        // Remove only this app's files; the rest may still belong to a sibling app.
        const cache = await caches.open(name);
        const keys = await cache.keys();
        const own = keys.filter((req) => req.url.startsWith(self.registration.scope));
        await Promise.all(own.map((req) => cache.delete(req)));
        if (own.length === keys.length) await caches.delete(name);
      }
      await self.clients.claim();
    })()
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET" || !req.url.startsWith(self.registration.scope)) return;

  if (req.mode === "navigate") {
    event.respondWith(
      (async () => {
        const cache = await caches.open(CACHE_NAME);
        try {
          const res = await fetch(req);
          if (res.ok) event.waitUntil(cachePage(cache, res.clone()).catch(() => {}));
          return res;
        } catch (err) {
          const page = await cache.match(absolute("./index.html"));
          if (page) return page;
          throw err;
        }
      })()
    );
    return;
  }

  event.respondWith(
    (async () => {
      const cache = await caches.open(CACHE_NAME);
      const cached = await cache.match(req);
      // The file name changes with the content, so a cached asset is always current.
      if (cached && isHashedAsset(req.url)) return cached;
      const refresh = fetch(req).then(async (res) => {
        if (res.ok) await cache.put(req, res.clone());
        return res;
      });
      if (!cached) return refresh;
      event.waitUntil(refresh.catch(() => {}));
      return cached;
    })()
  );
});
