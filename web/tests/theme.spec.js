import {expect, test} from '@playwright/test';
import {call, clickUi, ready} from './helpers.js';

test('system theme restores the browser palette and follows live changes', async ({page}) => {
 await page.emulateMedia({colorScheme:'dark'});
 await ready(page);
 await call(page,'document_new',{discard:true});
 const view=async()=>(await call(page,'document_state')).response.result.view;
 const expectTheme=async(theme,resolved_dark)=>{
  await expect.poll(view).toMatchObject({theme,resolved_dark});
  const screenshot=await page.locator('#erlu').screenshot();
  const red=await page.evaluate(async(data)=>{
   const image=new Image();
   image.src='data:image/png;base64,'+data;
   await image.decode();
   const ctx=document.createElement('canvas').getContext('2d');
   ctx.drawImage(image,-Math.floor(image.width/4),-Math.floor(image.height/2));
   return ctx.getImageData(0,0,1,1).data[0];
  },screenshot.toString('base64'));
  expect(resolved_dark ? red<64 : red>210).toBe(true);
 };
 await expectTheme('system',true);

 await clickUi(page,'menu.view');
 await clickUi(page,'view.theme.light');
 await expectTheme('light',false);
 await page.emulateMedia({colorScheme:'light'});
 await page.emulateMedia({colorScheme:'dark'});
 await expectTheme('light',false);

 await clickUi(page,'menu.view');
 await clickUi(page,'view.theme.system');
 await expectTheme('system',true);
 await page.emulateMedia({colorScheme:'light'});
 await expectTheme('system',false);

 await clickUi(page,'menu.view');
 await clickUi(page,'view.theme.dark');
 await expectTheme('dark',true);
 await clickUi(page,'menu.view');
 await clickUi(page,'view.theme.system');
 await expectTheme('system',false);
});
