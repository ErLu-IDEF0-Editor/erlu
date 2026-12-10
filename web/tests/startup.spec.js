import {test,expect} from '@playwright/test';
import {execFileSync} from 'node:child_process';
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
 test.setTimeout(120000);
 await ready(page,'./editor.html?lang=en');
 await call(page,'block_update',{id:2,title:'Language menu test'});
 for(const language of languages){
  await clickUi(page,'menu.language');
  await expect.poll(()=>page.evaluate(()=>Object.keys(window.erluRuntime.uiSnapshot().targets).filter(id=>id.startsWith('language.')).sort())).toEqual(languages.map(code=>`language.${code}`).sort());
  await clickUi(page,`language.${language}`);
  if(language!=='en'){
   await expect.poll(()=>page.evaluate(code=>window.erluRuntime.uiSnapshot().targets[`language.${code}`]?.value,language)).toBe('downloaded');
   await clickUi(page,`language.${language}`);
  }
  await expect.poll(()=>page.evaluate(()=>Object.keys(window.erluRuntime.uiSnapshot().targets).some(id=>id.startsWith('language.')))).toBe(false);
  await expect.poll(async()=>(await call(page,'document_state')).response.result.view.language).toBe(language);
  await expect(page.locator('#editor-language')).toHaveValue(language);
 }
 const frame=await page.evaluate(()=>window.erluRuntime.uiSnapshot().frame);
 await page.mouse.move(500,400);
 await expect.poll(()=>page.evaluate(()=>window.erluRuntime.uiSnapshot().frame)).toBeGreaterThan(frame);
});

test('a language download shows progress and can be retried and selected offline',async({page,context},testInfo)=>{
 test.setTimeout(90000);
 const fontRequests=[];
 page.on('request',request=>{if(request.url().includes('/language-packs/cjk-'))fontRequests.push(request.url());});
 await page.addInitScript(()=>{
  const original=window.fetch;
  window.fetch=async(input,options)=>{
   const response=await original(input,options);
   if(!String(input).includes('/language-packs/cjk-'))return response;
   let received=0, paused=false;
   const body=response.body.pipeThrough(new TransformStream({
    async transform(chunk,controller){
     controller.enqueue(chunk);
     received+=chunk.length;
     if(!paused&&received>=524288){
      paused=true;
      await new Promise(resolve=>{window.resumeFontDownload=resolve;});
     }
    },
   }));
   return new Response(body,{headers:response.headers,status:response.status});
  };
 });
 let rejectFirst=true;
 await page.route('**/language-packs/cjk-*.ttf',async route=>{
  if(rejectFirst){
   rejectFirst=false;
   await route.abort('failed');
  }else await route.continue();
 });
 await ready(page,'./editor.html?lang=ru');
 const initial=(await call(page,'document_state')).response.result.document;
 const openModel=()=>call(page,'document_open',{json:JSON.stringify(initial),discard:true});
 expect((await openModel()).ok).toBe(true);
 expect(fontRequests).toHaveLength(0);
 await clickUi(page,'menu.language');
 await clickUi(page,'language.zh');
 const status=code=>page.evaluate(id=>window.erluRuntime.uiSnapshot().targets[id]?.value,code);
 await expect.poll(()=>status('language.zh')).toBe('retry');
 try {
  await clickUi(page,'language.zh');
  await page.waitForFunction(()=>typeof window.resumeFontDownload==='function');
  await expect.poll(()=>status('language.progress.zh')).toMatch(/^[1-9]\d?$/);
  await expect(page.locator('html')).toHaveAttribute('lang','ru');
  await page.screenshot({path:testInfo.outputPath('language-download.png')});
 } finally {await page.evaluate(()=>window.resumeFontDownload?.());}
 await expect.poll(()=>status('language.zh'),{timeout:15000}).toBe('downloaded');
 await expect(page.locator('html')).toHaveAttribute('lang','ru');
 await page.evaluate(()=>navigator.serviceWorker.ready);
 await page.waitForFunction(()=>Boolean(navigator.serviceWorker.controller));
 await context.setOffline(true);
 await page.reload();
 await page.waitForFunction(()=>window.erluReady);
 expect((await openModel()).ok).toBe(true);
 await clickUi(page,'menu.language');
 await expect.poll(()=>status('language.zh')).toBe('downloaded');
 await clickUi(page,'language.zh');
 await expect(page.locator('html')).toHaveAttribute('lang','zh');
 expect(fontRequests).toHaveLength(2);
 await page.reload();
 await page.waitForFunction(()=>window.erluReady);
 await expect(page.locator('html')).toHaveAttribute('lang','zh');
 await context.setOffline(false);
});

test('opening a multilingual model loads its fonts independently of the UI language',async({page},testInfo)=>{
 const requests=[];
 let releaseFonts;
 const waitForFonts=new Promise(resolve=>{releaseFonts=resolve;});
 await page.route('**/language-packs/*.ttf',async route=>{
  await waitForFonts;
  await route.continue();
 });
 page.on('request',request=>{
  if(/\/language-packs\/(cjk|hangul)-.*\.ttf$/.test(request.url())) requests.push(request.url());
 });
 await ready(page,'./editor.html?lang=ru');
 expect(requests).toHaveLength(0);
 const document=(await call(page,'document_state')).response.result.document;
 document.diagrams['1'].blocks['2'].title='Модель 中文 한글';
 expect((await call(page,'document_open',{json:JSON.stringify(document),discard:true})).ok).toBe(true);
 let pdf;
 try {
  await expect.poll(()=>requests.length).toBe(2);
  await clickUi(page,'menu.file');
  await clickUi(page,'menu.export.pdf');
  const download=page.waitForEvent('download');
  await clickUi(page,'export.pdf.save');
  releaseFonts();
  pdf=await download;
 } finally {releaseFonts();}
 const file=testInfo.outputPath('multilingual-model.pdf');
 await pdf.saveAs(file);
 const text=execFileSync('pdftotext',[file,'-'],{encoding:'utf8'});
 expect(text).toMatch(/Модель\s+中文\s+한글/);
 await expect(page.locator('html')).toHaveAttribute('lang','ru');
 expect(requests).toHaveLength(2);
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
 await page.waitForFunction(()=>window.erluReady);
 expect((await call(page,'document_state')).response.result.view.language).toBe('pt');
 await expect(page.locator('html')).toHaveAttribute('lang','pt');
 await expect(page).toHaveTitle('Editor erlu IDEF0');
});
