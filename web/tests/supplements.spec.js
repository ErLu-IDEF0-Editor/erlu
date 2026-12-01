import {expect, test} from '@playwright/test';
import {call, clickUi, ready} from './helpers.js';

test('create, navigate and annotate standalone IDEF0 diagrams', async ({page}) => {
 await ready(page);
 const run=async(action,args)=>{
  const response=await call(page,action,args);
  expect(response.ok,response.error?.message).toBe(true);
  return response.response.result;
 };
 await run('document_new', {discard:true});
 await run('language_set', {language:'en'});
 const {diagram:source}=await run('decompose', {block:2});
 const {id:child}=await run('block_create', {
  diagram:source, pos:{x:-45,y:0}, title:'Review the order',
 });
 const state=async()=>run('document_state');

 await clickUi(page, 'menu.diagrams');
 await clickUi(page, 'diagrams.create.tree.branch');
 await expect.poll(async()=>(await state()).view.diagram).not.toBe(source);
 const tree=(await state()).view.diagram;
 expect((await state()).document.diagrams[tree].supplement).toMatchObject({kind:'node_tree',source});
 await clickUi(page, 'tree.node.'+child);
 expect((await state()).view).toMatchObject({diagram:source,selection:[child]});

 await clickUi(page, 'menu.diagrams');
 await clickUi(page, 'diagrams.create.feo');
 const feo=(await state()).view.diagram;
 expect((await state()).document.diagrams[feo].supplement).toMatchObject({kind:'feo',source});
 await clickUi(page, 'menu.diagrams');
 await clickUi(page, 'diagrams.properties');
 await clickUi(page, 'diagrams.notes');
 await page.keyboard.type('Training view for new reviewers');
 await clickUi(page, 'diagrams.apply');
 expect((await state()).document.diagrams[feo].supplement.notes).toBe('Training view for new reviewers');
 const {text}=await run('export_svg', {diagram:feo,light:true});
 expect(text).toContain('Training view for new reviewers');
 expect((await state()).document.diagrams[source].blocks[child].title).toBe('Review the order');

 const {json}=await run('document_serialize');
 await run('document_open', {json,discard:true});
 await clickUi(page, 'menu.diagrams');
 await clickUi(page, 'diagrams.open.'+feo);
 expect((await state()).view.diagram).toBe(feo);
});
