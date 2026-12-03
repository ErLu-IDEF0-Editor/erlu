import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { ready, clickUi, call } from './helpers.js';

test('review a Ramus child arrow, reply and compare the next named version', async ({ page, browser }, testInfo) => {
  test.setTimeout(150000);
  page.setDefaultTimeout(10000);
  await ready(page);
  const dropArchive = async name => {
    const bytes = await readFile(new URL('../../crates/erlu-core/tests/fixtures/ramus/' + name, import.meta.url));
    await page.evaluate(({name, base64}) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File([Uint8Array.from(atob(base64), c => c.charCodeAt(0))], name));
      document.querySelector('canvas').dispatchEvent(new DragEvent('drop', { bubbles: true, dataTransfer }));
    }, {name, base64: bytes.toString('base64')});
  };
  await dropArchive('two-models.rsf');
  await clickUi(page, 'ramus.models');
  await clickUi(page, 'ramus.model.819');
  await clickUi(page, 'ramus.models');
  await clickUi(page, 'ramus.model.3');
  const targetValue = key => page.evaluate(k => window.erluRuntime.uiSnapshot().targets[k]?.value, key);
  const previous = (await call(page, 'document_state')).response.result.document;
  const expectedSheet = await targetValue('ramus.change.1');
  expect(expectedSheet).toBeTruthy();
  await clickUi(page, 'ramus.change.1');
  await expect.poll(() => targetValue('ramus.preview.diagram')).toBe(expectedSheet);
  expect((await call(page, 'document_state')).response.result.document).toEqual(previous);
  await clickUi(page, 'ramus.preview.close');
  await clickUi(page, 'ramus.accept');
  const run = async (name, args = {}) => {
    const result = await call(page, name, args);
    expect(result.ok, result.error?.message).toBe(true);
    return result.response.result;
  };
  const reviewVersion = async name => {
    await clickUi(page, 'versions.name');
    await page.keyboard.insertText(name);
    await clickUi(page, 'versions.save');
    const download = page.waitForEvent('download');
    await clickUi(page, 'review.export');
    const path = testInfo.outputPath(name + '.html');
    await (await download).saveAs(path);
    return pathToFileURL(path).href;
  };
  await expect.poll(async () => (await run('document_state')).document.meta.title).toBe('Enterprise activity');
  const imported = (await run('document_state')).document;
  await dropArchive('truncated.rsf');
  await expect.poll(() => targetValue('document.status')).toMatch(/ramus_import/);
  expect((await run('document_state')).document).toEqual(imported);
  await clickUi(page, 'menu.edit');
  await clickUi(page, 'menu.versions');
  const original = await reviewVersion('Original');
  const reviewer = await browser.newContext({ offline: true });
  try {
    const local = await reviewer.newPage();
    await local.goto(original);
    const data = JSON.parse(await local.locator('#package').textContent());
    const diagram = Object.values(data.snapshot.diagrams).find(d => Object.values(d.arrows).some(a => a.ramus_id === 645));
    const arrow = Object.values(diagram.arrows).find(a => a.ramus_id === 645);
    await local.selectOption('#sheet', String(diagram.id));
    await local.selectOption('#target', 'arrow:' + arrow.id);
    await local.fill('#body', 'Remove the obsolete output.');
    await local.click('#add');
    const feedback = local.waitForEvent('download');
    await local.click('#download');
    const path = testInfo.outputPath('comments.json');
    await (await feedback).saveAs(path);
    const {comments: [comment]} = JSON.parse(await readFile(path, 'utf8'));

    await page.bringToFront();
    const importFile = async () => {
      const chooser = page.waitForEvent('filechooser');
      await clickUi(page, 'review.import');
      await (await chooser).setFiles(path);
    };
    await importFile();
    await clickUi(page, 'review.panel');
    await clickUi(page, 'review.edit.' + comment.id);
    await clickUi(page, 'review.reply.' + comment.id);
    await page.keyboard.insertText('Deleted the arrow.');
    await clickUi(page, 'review.resolved.' + comment.id);
    await clickUi(page, 'review.save.' + comment.id);
    await importFile();
    const state = await run('document_state');
    const threads = state.document.extensions['erlu.review'].data.threads;
    expect(Object.keys(threads)).toEqual([comment.id]);
    expect(threads[comment.id].reply).toBe('Deleted the arrow.');
    expect(threads[comment.id].resolved).toBe(true);
    await run('objects_delete', {ids: [arrow.id]});
    await local.goto(await reviewVersion('Revised'));
    await local.locator('#history summary').click();
    await expect(local.locator('#history')).toContainText('Deleted the arrow.');
    await expect(local.locator('#history')).toContainText('Object removed');
    await expect(local.locator('#history figure svg')).toHaveCount(2);
  } finally {
    await reviewer.close();
  }
});
