import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { call, clickUi, ready } from './helpers.js';

test('opens a real BP1 as IDEF0 and keeps the parent interface', async ({ page }) => {
  test.skip(!process.env.BP1_SAMPLES, 'Requires the local Process Modeler sample files');
  await ready(page);
  const data = await readFile(join(process.env.BP1_SAMPLES, 'Standard', 'Procmod.bp1'));
  const snapshot = async () => (await call(page, 'document_state')).response.result.document;
  const original = await snapshot();
  async function drop(bytes) {
    await page.evaluate(base64 => {
      const payload = new DataTransfer();
      payload.items.add(new File([Uint8Array.from(atob(base64), c => c.charCodeAt(0))], 'Procmod.bp1'));
      document.querySelector('canvas').dispatchEvent(new DragEvent('drop', { bubbles: true, dataTransfer: payload }));
    }, bytes.toString('base64'));
  }
  await drop(data);
  await page.waitForFunction(() => window.erluRuntime.uiSnapshot().targets['ramus.accept']);
  expect(await snapshot()).toEqual(original);
  await clickUi(page, 'ramus.accept');
  await expect.poll(async () => (await snapshot()).meta.title).toBe('Context Diagram');

  const model = await snapshot();
  const root = model.diagrams[model.root];
  const child = model.diagrams[Object.values(root.blocks)[0].child];
  const output = Object.values(child.arrows).find(a => a.label === 'Completed Context Diagram');
  expect(output.interface.stub).toBe(false);
  expect(root.arrows[output.interface.parent_arrow].label).toBe(output.label);

  await drop(data.subarray(0, data.length / 2));
  await expect.poll(() => page.evaluate(() => window.erluRuntime.uiSnapshot().targets['document.status']?.value))
    .toMatch(/unsupported_bp1_structure/);
  expect(await snapshot()).toEqual(model);
});
