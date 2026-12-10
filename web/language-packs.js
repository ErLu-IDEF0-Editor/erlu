const languageFonts = {zh: ['cjk'], ja: ['cjk'], ko: ['hangul']};
const scriptFonts = {
  cjk: /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u,
  hangul: /\p{Script=Hangul}/u,
};

export function createLanguagePacks(manifest, getHandle) {
  const installed = new Set(['en']);
  const downloads = new Map();
  const downloadedBytes = new Map();
  const loading = new Map();
  const failed = new Set();
  const cached = new Set();
  const fontFailures = new Set();
  const scope = new URL('./', document.baseURI);
  const cache = globalThis.caches?.open(`erlu-language-packs:${scope.pathname}`).catch(() => null);
  const urlFor = asset => new URL(asset.url, scope);
  const repaint = () => getHandle()?.repaint();

  function assetsFor(language) {
    return [manifest.catalogs[language], ...(languageFonts[language] ?? []).map(name => manifest.fonts[name])];
  }

  function state(language) {
    if (installed.has(language)) return -1;
    if (!Object.hasOwn(manifest.catalogs, language)) return -2;
    if (loading.has(language)) {
      const assets = assetsFor(language);
      const total = assets.reduce((sum, asset) => sum + asset.bytes, 0);
      const received = assets.reduce((sum, asset) => sum + (downloadedBytes.get(asset.url) ?? 0), 0);
      return Math.min(100, Math.floor(received * 100 / total));
    }
    if (failed.has(language)) return -3;
    return assetsFor(language).every(asset => cached.has(asset.url)) ? -4 : -2;
  }

  async function read(asset) {
    const abort = new AbortController();
    let timer;
    const watch = () => {
      clearTimeout(timer);
      timer = setTimeout(() => abort.abort(), 30000);
    };
    try {
      watch();
      const response = await fetch(urlFor(asset), {signal: abort.signal, cache: 'no-store'});
      if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}`);
      const reader = response.body.getReader();
      const bytes = new Uint8Array(asset.bytes);
      let received = 0;
      while (true) {
        watch();
        const {done, value} = await reader.read();
        if (done) break;
        if (received + value.length > bytes.length) throw new Error('Invalid language asset size');
        bytes.set(value, received);
        received += value.length;
        downloadedBytes.set(asset.url, received);
        repaint();
      }
      if (received !== bytes.length) throw new Error('Incomplete language asset');
      return bytes;
    } finally {
      clearTimeout(timer);
      abort.abort();
    }
  }

  function installAsset(asset, install) {
    if (downloads.has(asset.url)) return downloads.get(asset.url);
    const pending = (async () => {
      const store = await cache;
      const url = urlFor(asset);
      const hit = await store?.match(url).catch(() => null);
      if (hit) {
        const buffer = await hit.arrayBuffer().catch(() => null);
        if (buffer?.byteLength === asset.bytes && install(new Uint8Array(buffer))) {
          downloadedBytes.set(asset.url, buffer.byteLength);
          cached.add(asset.url);
          return;
        }
        await store.delete(url).catch(() => {});
        cached.delete(asset.url);
      }
      downloadedBytes.set(asset.url, 0);
      const bytes = await read(asset);
      if (!install(bytes)) throw new Error('Invalid language asset');
      if (store) {
        try {
          await store.put(url, new Response(bytes));
          cached.add(asset.url);
        } catch (error) {
          console.warn('Could not save language asset for offline use', error);
        }
      }
    })();
    downloads.set(asset.url, pending);
    pending.catch(() => {
      downloads.delete(asset.url);
      downloadedBytes.delete(asset.url);
    });
    return pending;
  }

  function font(name) {
    return installAsset(manifest.fonts[name], bytes => getHandle().install_font(name, bytes));
  }

  function load(language) {
    if (installed.has(language)) return Promise.resolve();
    if (loading.has(language)) return loading.get(language);
    if (!Object.hasOwn(manifest.catalogs, language)) return Promise.reject(new Error('Unknown language'));
    failed.delete(language);
    const pending = Promise.allSettled([
      installAsset(manifest.catalogs[language], bytes => getHandle().install_catalog(language, new TextDecoder().decode(bytes))),
      ...(languageFonts[language] ?? []).map(font),
    ]).then(results => {
      const failure = results.find(result => result.status === 'rejected');
      if (failure) {
        failed.add(language);
        throw failure.reason;
      }
      installed.add(language);
    }).finally(() => {
      loading.delete(language);
      repaint();
    });
    loading.set(language, pending);
    repaint();
    return pending;
  }

  async function discoverCached() {
    const store = await cache;
    if (!store) return;
    const assets = [...Object.values(manifest.catalogs), ...Object.values(manifest.fonts)];
    await Promise.all(assets.map(async asset => {
      if (await store.match(urlFor(asset)).catch(() => null)) cached.add(asset.url);
    }));
    repaint();
  }

  function loadForText(text, background = false) {
    const fonts = Object.entries(scriptFonts)
      .filter(([name, script]) => script.test(text) && !(background && fontFailures.has(name)));
    return Promise.all(fonts.map(([name]) => font(name).then(
      () => fontFailures.delete(name),
      error => {
        fontFailures.add(name);
        throw error;
      },
    )));
  }

  return {
    state, load, loadForText, discoverCached,
    supports: language => language === 'en' || Object.hasOwn(manifest.catalogs, language),
    retryFonts: () => fontFailures.clear(),
  };
}
