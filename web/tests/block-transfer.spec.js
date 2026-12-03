import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { ready, clickUi, call } from './helpers.js';

const file = new URL('../../crates/erlu-core/tests/fixtures/validation/function-transfer.idef0', import.meta.url);
const run = async (page, action, args = {}) => {
  const r = await call(page, action, args);
  expect(r.ok, r.error?.message).toBe(true);
  return r.response.result;
};
test('preview, cancel, apply and undo the same transfer', async ({page}) => {
  await ready(page);
  await run(page, 'document_open', {json:await readFile(file,'utf8'),discard:true});
  await run(page, 'navigate', {diagram:6});
  await run(page, 'selection_set', {ids:[40]});
  const before = await run(page,'document_serialize');
  const preview = async () => {
    await clickUi(page, 'menu.edit');
    await clickUi(page, 'menu.transfer');
    await clickUi(page, 'transfer.destination');
    await clickUi(page, 'transfer.destination.26');
    expect(Number(await page.evaluate(() => window.erluRuntime.uiSnapshot().targets['transfer.report'].value))).toBeGreaterThanOrEqual(4);
  };
  await preview();
  await clickUi(page,'transfer.cancel');
  expect(await run(page,'document_serialize')).toEqual(before);
  await preview();
  await clickUi(page,'transfer.apply');
  const state = await run(page,'document_state');
  expect(state.view.diagram).toBe(26);
  expect(state.view.selection).toEqual([40]);
  expect(state.document.diagrams[26].blocks[40].title).toBe('Inspect sample');
  await run(page,'undo');
  expect((await run(page,'document_state')).document.diagrams[6].blocks[40].number).toBe('A3');
});

// Benchmark mutations use real mouse and keyboard input. The runtime is used
// outside the timed task to load the same model, and inside it to locate ports.
function gestures(page) {
  const frame = async () => {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  };
  const screen = (x,y) => page.evaluate(({x,y}) => {
    const r = window.erluRuntime.uiSnapshot().targets.canvas;
    const scale = Math.min((r.width-40)/297,(r.height-40)/210);
    return [r.x+r.width/2+scale*x,r.y+r.height/2+scale*y];
  }, {x,y});
  const click = async (x,y,button='left') => {
    const p=await screen(x,y);
    await page.mouse.move(...p); await frame();
    await page.mouse.click(...p,{button}); await frame();
  };
  const drag = async (x,y,X,Y) => {
    const start=await screen(x,y), finish=await screen(X,Y);
    await page.mouse.move(...start); await frame(); await page.mouse.down(); await frame();
    await page.mouse.move(...finish,{steps:10}); await frame(); await page.mouse.up(); await frame();
  };
  return {frame,screen,click,drag};
}

async function reconstruct(page) {
  const {frame,screen,click,drag}=gestures(page);
  const doc=async ()=>(await run(page,'document_state')).document;
  const corrections=[];
  await drag(-80+53*.35,10,53*.75,0);
  expect((await doc()).diagrams[6].arrows[41].to.anchor.id).toBe(10);
  corrections.push('redirect parent control');
  await click(-23,10+26.5*.85); await frame();
  const offset=(await doc()).diagrams[6].arrows[42].from.anchor.t;
  await drag(-27,10+26.5*offset,53,26.5*.75);
  expect((await doc()).diagrams[6].arrows[42].from.anchor.id).toBe(10);
  corrections.push('redirect parent output');
  await click(24,13,'middle');
  await click(-53.5,23.25,'right');
  const created = Object.values((await doc()).diagrams[26].blocks).find(b=>b.title==='Function');
  expect(created).toBeTruthy();
  await page.mouse.dblclick(...await screen(created.pos.x+created.size.x/2,created.pos.y+created.size.y/2),{delay:60}); await frame();
  const opened = await page.screenshot();

  // Title and OK in the legacy Edit block window at the default layout.
  await page.mouse.click(100,93); await page.keyboard.press('Control+a');
  await page.keyboard.insertText('Inspect sample'); await page.mouse.click(40,184); await frame();
  const sheet=(await doc()).diagrams[26];
  const block=Object.values(sheet.blocks).find(b=>b.title==='Inspect sample');

  if(!block)await test.info().attach("rename-window",{body:opened,contentType:"image/png"});
  expect(block).toBeTruthy();
  for(const parent of [41,42]) {
    const stub=Object.values(sheet.arrows).find(a=>a.interface?.parent_arrow===parent);
    const t=stub.interface.t;
    if(parent===41)await drag(-148.5+297*t,-79.8,block.pos.x+block.size.x*.35,block.pos.y);
    else await drag(148.5,-79.8+168*t,block.pos.x+block.size.x,block.pos.y+block.size.y*.85);
    expect((await doc()).diagrams[26].arrows[stub.id].interface.stub).toBe(false);
    corrections.push('connect '+parent);
  }
  await click(-95,-45,'middle'); await click(-53.5,23.25);
  await page.keyboard.press('Delete'); await frame();
  await click(24,13,'middle'); await click(-53.5,23.25);
  return {id:block.id,corrections};
}

async function previewAndApply(page) {
  await clickUi(page,'menu.edit');
  await clickUi(page,'menu.transfer');
  await clickUi(page,'transfer.destination');
  await clickUi(page,'transfer.destination.26');
  await page.waitForFunction(()=>Number(window.erluRuntime.uiSnapshot().targets['transfer.report']?.value)>=4);
  await clickUi(page,'transfer.apply');
  return {id:40,corrections:[]};
}

test('time both transfer workflows with mouse and keyboard',async ({page})=>{
  test.skip(!process.env.ERLU_TRANSFER_BASELINE_URL,'requires the pre-change build at a second origin');
  test.setTimeout(420000);
  {
    const json=await readFile(file,'utf8');
    const samples={legacy:[],transfer:[]};
    for(let pair=0;pair<6;pair++){
      const results={};
      for(const mode of (pair%2 ? ['transfer','legacy']:['legacy','transfer'])){
        const tab=page;
        await ready(tab,mode==='transfer'?'./editor.html':process.env.ERLU_TRANSFER_BASELINE_URL);
        await run(tab,'document_open',{json,discard:true});
        await run(tab,'arrow_update',{id:41});
        await run(tab,'navigate',{diagram:6});
        await run(tab,'selection_set',{ids:[40]});
        await gestures(tab).frame();
        console.log(`Starting pair ${pair}, ${mode}`);
        const start=performance.now();
        const {id,corrections}=await (mode==='transfer'?previewAndApply(tab):reconstruct(tab));
        const ms=performance.now()-start;
        const {document:d,view}=await run(tab,'document_state');
        expect(view.diagram).toBe(26);expect(view.selection).toEqual([id]);
        expect(d.diagrams[6].blocks[40]).toBeUndefined();
        const target=d.diagrams[26].blocks[id];
        expect(target.title).toBe('Inspect sample');expect(target.number).toBe('A13');
        expect(Math.abs(target.pos.x+80)).toBeLessThan(0.5);
        expect(Math.abs(target.pos.y-10)).toBeLessThan(0.5);
        const flows=[41,42].map(n=>{
          const parent=d.diagrams[6].arrows[n];
          const arrow=Object.values(d.diagrams[26].arrows).find(a=>a.interface?.parent_arrow===n);
          expect(arrow.interface.stub).toBe(false);
          const attach=n===41?arrow.to:arrow.from;
          expect(attach.anchor.id).toBe(id);
          return [parent.from.anchor.id,parent.to.anchor.id,arrow.label,arrow.interface.port,attach.anchor.port];
        });
        results[mode]={flows,diagnostics:(await run(tab,'validate')).map(v=>v.code).sort()};
        if(pair)samples[mode].push({ms:Math.round(ms),repairs:corrections.length});
      }
      expect(results.legacy).toEqual(results.transfer);
    }
    console.log('TRANSFER_GUI_BENCH '+JSON.stringify(samples));
  }
});
