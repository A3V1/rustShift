const prefix = 'rustshift-' + self.registration.scope + '-';
const cacheName = prefix + 'CACHE_ID';
const files = ['index.html','app.css','browser.js','app.js','yaml.js','offline.html','manifest.webmanifest','icon-192.png','icon-512.png']
  .map(name => new URL(name, self.registration.scope).href);
self.addEventListener('install', event => event.waitUntil((async () => {
  const cache = await caches.open(cacheName);
  await cache.addAll(files.map(url => new Request(url, {cache:'reload'})));
  await self.skipWaiting();
})()));
self.addEventListener('activate', event => event.waitUntil((async () => {
  for (const key of await caches.keys()) {
    if (key.startsWith(prefix) && key !== cacheName) await caches.delete(key);
  }
  await self.clients.claim();
})()));
self.addEventListener('fetch', event => {
  const req = event.request;
  if (req.method !== 'GET' || req.destination === '') return;
  const href = new URL(req.url);
  href.search = '';
  const key = href.href === self.registration.scope ? files[0] : href.href;
  if (!files.includes(key)) return;
  event.respondWith(caches.open(cacheName).then(async cache => (await cache.match(key)) || fetch(req)));
});
