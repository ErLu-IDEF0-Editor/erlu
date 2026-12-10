import {test,expect} from '@playwright/test';
import {ready,call,clickUi} from './helpers.js';
import {translations} from '../site/translations.js';

const languages=Object.keys(translations);

test('startup retries an interrupted WASM response without using either cache',async({page})=>{
 await page.addInitScript(()=>{
  const fetchOriginal=window.fetch;
  window.wasmCacheModes=[];
  window.fetch=(input,options)=>{
   if(!String(input).endsWith('_bg.wasm'))return fetchOriginal(input,options);
   window.wasmCacheModes.push(options?.cache);
   if(window.wasmCacheModes.length>1)return fetchOriginal(input,options);
   // Valid WASM header, followed by a broken connection before the next chunk.
   let sentHeader=false;
   return Promise.resolve(new Response(new ReadableStream({
    pull(controller){
     if(sentHeader)controller.error(new DOMException('The operation was aborted.','AbortError'));
     else controller.enqueue(new Uint8Array([0,97,115,109,1,0,0,0]));
     sentHeader=true;
    },
   })));
  };
 });
 await ready(page,'./editor.html?lang=ru');
 expect(await page.evaluate(()=>window.wasmCacheModes)).toEqual(['default','no-store']);
 await expect(page.locator('html')).toHaveAttribute('lang','ru');
 await expect(page.locator('#loading')).toBeHidden();
 await expect(page.locator('link[rel="preload"][href$="_bg.wasm"]')).toHaveCount(0);
});

test('a failed WASM download shows an actionable error instead of a blank or endless loading screen',async({page})=>{
 await page.route('**/*_bg.wasm',route=>route.abort('failed'));
 await page.goto('./editor.html?lang=ru');
 await expect(page.locator('#loading-message')).toHaveText('Не удалось запустить редактор.');
 await expect(page.locator('#retry')).toBeVisible();
 await expect(page.locator('#loading-detail')).toContainText('WASM download (3/3,');
 expect(await page.locator('#editor-language option').count()).toBe(languages.length);
});

test('the app language menu lists and selects all supported languages while rendering keeps running',async({page})=>{
 await ready(page);
 await call(page,'block_update',{id:2,title:'Language menu test'});
 for(const language of languages){
  await clickUi(page,'menu.language');
  await expect.poll(()=>page.evaluate(()=>Object.keys(window.erluRuntime.uiSnapshot().targets).filter(id=>id.startsWith('language.')).sort())).toEqual(languages.map(code=>`language.${code}`).sort());
  await clickUi(page,`language.${language}`);
  await expect.poll(()=>page.evaluate(()=>Object.keys(window.erluRuntime.uiSnapshot().targets).some(id=>id.startsWith('language.')))).toBe(false);
  await expect.poll(async()=>(await call(page,'document_state')).response.result.view.language).toBe(language);
  await expect(page.locator('#editor-language')).toHaveValue(language);
 }
 const frame=await page.evaluate(()=>window.erluRuntime.uiSnapshot().frame);
 await page.mouse.move(500,400);
 await expect.poll(()=>page.evaluate(()=>window.erluRuntime.uiSnapshot().frame)).toBeGreaterThan(frame);
});

test('online navigation replaces a stale cached editor and preserves all language choices',async({page})=>{
 await ready(page);await page.evaluate(()=>navigator.serviceWorker.ready);
 await page.reload();
 await page.waitForFunction(()=>Boolean(navigator.serviceWorker.controller)&&window.erluRuntime?.actionSpecs().length>30);
 await page.evaluate(async()=>{
  const names=await caches.keys();
  for(const name of names)if(name.startsWith('erlu:')){
   const cache=await caches.open(name);
   for(const path of ['editor.html','editor.html?lang=pt-BR'])await cache.put(new URL(path,location.href),new Response('<h1>Stale editor</h1>',{headers:{'Content-Type':'text/html'}}));
  }
 });
 await page.goto('./editor.html?lang=pt-BR');
 await expect(page.locator('#editor-language option')).toHaveCount(languages.length);
 await page.waitForFunction(()=>window.erluRuntime?.actionSpecs().length>30);
 expect((await call(page,'document_state')).response.result.view.language).toBe('pt');
 await expect(page.locator('html')).toHaveAttribute('lang','pt');
 await expect(page).toHaveTitle('Editor erlu IDEF0');
});
