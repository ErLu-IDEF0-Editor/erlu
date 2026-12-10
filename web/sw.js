// New versions wait for all existing tabs to close. Never reload an editing tab.
const scope = new URL(self.registration.scope);
const CACHE_PREFIX = 'erlu:' + scope.pathname + ':';
const CACHE = CACHE_PREFIX + 'erlu-0.1.0';
self.addEventListener('install',event=>event.waitUntil(fetch('./precache.json',{cache:'no-store'}).then(r=>r.json()).then(files=>caches.open(CACHE).then(cache=>cache.addAll(files)))));
self.addEventListener('activate',event=>event.waitUntil((async()=>{
 const keys=await caches.keys();
 await Promise.all(keys.filter(key=>key.startsWith(CACHE_PREFIX)&&key!==CACHE).map(key=>caches.delete(key)));
 // The first visit can go offline as soon as precaching finishes.
 await self.clients.claim();
})()));
// Only explicit user action activates an update while an editing tab is open.
self.addEventListener('message',event=>{if(event.data?.type==='activate-update')self.skipWaiting();});
self.addEventListener('fetch',event=>{
 if(event.request.method!=='GET'||new URL(event.request.url).origin!==self.location.origin)return;
 const path = new URL(event.request.url).pathname;
 if (event.request.cache === 'no-store' || !path.startsWith(scope.pathname)
     || path.startsWith(scope.pathname + 'language-packs/')
     || path.startsWith(scope.pathname + 'dfd/')) return;
 // Online navigations must see new releases instead of an indefinitely cached UI.
 if(event.request.mode==='navigate'){
  event.respondWith(fetch(event.request).catch(()=>caches.open(CACHE).then(cache=>cache.match(event.request,{ignoreSearch:true}))));return;
 }
 event.respondWith(caches.open(CACHE).then(cache=>cache.match(event.request)).then(cached=>cached??fetch(event.request).then(response=>{
  if(response.ok){const clone=response.clone();caches.open(CACHE).then(cache=>cache.put(event.request,clone));}return response;
 })));
});
