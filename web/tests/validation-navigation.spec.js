import { expect, test } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { ready, clickUi, call } from './helpers.js';

const fixture = new URL('../../crates/erlu-core/tests/fixtures/validation/interface_tunnel_mismatch.idef0', import.meta.url);

async function run(page, action, args = {}) {
  const result = await call(page, action, args);
  expect(result.ok, result.error?.message).toBe(true);
  return result.response.result;
}
async function validate(page) {
  await clickUi(page, 'menu.tools');
  await clickUi(page, 'menu.validate');
}
async function sheetPdf(page, path) {
  await clickUi(page, 'menu.file');
  await clickUi(page, 'menu.export.pdf');
  const [download] = await Promise.all([page.waitForEvent('download'), clickUi(page, 'export.pdf.save')]);
  await download.saveAs(path);
  return execFileSync('pdftotext', ['-layout', path, '-'], {encoding:'utf8'});
}

test('navigate from a diagnosis, trace, repair and print the corrected ICOM', async ({page}, info) => {
  await ready(page);
  await run(page, 'document_open', {json:await readFile(fixture, 'utf8'), discard:true});
  const before = await run(page, 'document_serialize');
  async function checkSelection(sheet, arrow) {
    const view = (await run(page, 'document_state')).view;
    expect([view.diagram, view.selection]).toEqual([sheet, [arrow]]);
  }
  await validate(page);
  await clickUi(page, 'validation.interface_tunnel_mismatch.6.7');
  await checkSelection(6, 7);
  await clickUi(page, 'trace.sheet.1');
  await checkSelection(1, 3);
  await clickUi(page, 'trace.sheet.6');
  await checkSelection(6, 7);
  expect(await run(page, 'document_serialize')).toEqual(before);
  const original = await sheetPdf(page, info.outputPath('before.pdf'));
  expect(original).toMatch(/\bO1\b/);
  expect(original).not.toMatch(/\bC1\b/);
  await clickUi(page, 'trace.edit');
  await clickUi(page, 'arrow.tunnel.from');
  await clickUi(page, 'arrow.apply');
  const document = (await run(page, 'document_state')).document;
  expect(document.diagrams[6].arrows[7].from.tunneled).toBe(false);
  expect(document.diagrams[1].arrows[3].to.tunneled).toBe(false);
  await validate(page);
  for (const severity of ['warning','error']) {
    await page.waitForFunction(id => !!window.erluRuntime.uiSnapshot().targets[id], 'validation.empty.' + severity);
  }
  expect(await run(page, 'validate')).toEqual([]);
  await page.keyboard.press('Escape');
  const corrected = await sheetPdf(page, info.outputPath('after.pdf'));
  expect(corrected.match(/\bC1\b/g)).toHaveLength(1);
  expect(corrected).toMatch(/\bO1\b/);
  expect(corrected).toContain('Schedule');
});

test('a model-wide diagnosis opens the context sheet and clears the selection', async ({page}) => {
  await ready(page);
  const doc = JSON.parse(await readFile(fixture,'utf8'));
  doc.meta.purpose = '';
  await run(page,'document_open',{json:JSON.stringify(doc),discard:true});
  await run(page,'navigate',{diagram:6});
  await run(page,'selection_set',{ids:[7]});
  await validate(page);
  await clickUi(page,'validation.model_purpose.1.sheet');
  const view = (await run(page,'document_state')).view;
  expect([view.diagram,view.selection]).toEqual([1,[]]);
});
