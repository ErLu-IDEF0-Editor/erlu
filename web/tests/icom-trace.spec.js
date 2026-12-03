import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { ready, clickUi, call } from './helpers.js';

test('follow ordinary interfaces and a tunnel to the selected segment on another sheet', async ({ page }) => {
  await ready(page);
  const json = await readFile(new URL('../../crates/erlu-core/tests/fixtures/validation/icom-trace-valid.idef0', import.meta.url), 'utf8');
  const run = async (action, args) => {
    const result = await call(page, action, args);
    expect(result.ok, result.error?.message).toBe(true);
    return result.response.result;
  };
  await run('document_open', {json, discard:true});
  await run('selection_set', {ids:[5]});
  await clickUi(page,'trace.sheet.26');
  const view = async () => (await run('document_state', {})).view;
  await expect.poll(async () => (await view()).selection).toEqual([32]);
  expect((await view()).diagram).toBe(26);
  await run('selection_set', {ids:[28]});
  await clickUi(page,'trace.sheet.6');
  await expect.poll(async () => (await view()).selection).toEqual([7]);
  await clickUi(page,'trace.sheet.1');
  await expect.poll(async () => (await view()).selection).toEqual([3]);
});
