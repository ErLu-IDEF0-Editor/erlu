import {expect, test} from '@playwright/test';
import {call, clickUi, ready} from './helpers.js';

test('named versions show the graphical diff and restore the baseline', async ({page}) => {
 await ready(page);
 const run=async(name,args)=>{
  const value=await call(page,name,args);
  expect(value.ok,value.error?.message).toBe(true);
  return value.response.result;
 };
 await run('document_new',{discard:true});
 await run('view_set',{theme:'light'});
 await run('block_update',{id:2,title:'Before review'});
 await clickUi(page,'menu.edit');
 await clickUi(page,'menu.versions');
 await clickUi(page,'versions.name');
 await page.keyboard.insertText('Baseline');
 await clickUi(page,'versions.save');
 const saved=await run('version_list');
 expect(saved).toHaveLength(1);
 await run('block_update',{id:2,title:'After review'});
 const {id:added}=await run('block_create',{pos:{x:46,y:24},title:'Added function'});
 expect((await run('version_compare',{before:saved[0].id})).objects).toEqual([
  {id:2,object:'block',kind:'modified'},{id:added,object:'block',kind:'added'},
 ]);
 // The pane may already exist while the canvas still shows an older revision.
 // Retry the visual assertion, and exclude the legend from the pixel count.
 await expect(async()=>{
  const target=await page.evaluate(()=>window.erluRuntime.uiSnapshot().targets['versions.canvas.after']);
  expect(target?.enabled).toBe(true);
  expect(target.width).toBeGreaterThan(0);
  expect(target.height).toBeGreaterThan(0);
  const canvas=await page.locator('canvas').boundingBox();
  expect(canvas).not.toBeNull();
  const screenshot=await page.screenshot({clip:{
   x:canvas.x+target.x,y:canvas.y+target.y,
   width:target.width,height:target.height,
  }});
  const changes=await page.evaluate(async data=>{
   const image=new Image();
   image.src='data:image/png;base64,'+data;
   await image.decode();
   const canvas=document.createElement('canvas');
   canvas.width=image.width;
   canvas.height=image.height;
   const ctx=canvas.getContext('2d');
   ctx.drawImage(image,0,0);
   const pixels=ctx.getImageData(0,0,canvas.width,canvas.height).data;
   let added=0,modified=0;
   for(let i=0;i<pixels.length;i+=4){
    const [r,g,b]=[pixels[i],pixels[i+1],pixels[i+2]];
    if(r===8&&g===112&&b===76)added++;
    if(r===147&&g===91&&b===0)modified++;
   }
   return {added,modified};
  },screenshot.toString('base64'));
  expect(changes.added).toBeGreaterThan(50);
  expect(changes.modified).toBeGreaterThan(50);
 }).toPass({timeout:10000,intervals:[100,250,500]});
 await clickUi(page,'versions.restore');
 await clickUi(page,'versions.restore.confirm');
 expect((await run('object_get',{id:2})).object.title).toBe('Before review');
 await page.keyboard.press('Escape');
 await run('undo');
 expect((await run('object_get',{id:2})).object.title).toBe('After review');
});
