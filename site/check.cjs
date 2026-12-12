// Run against a built site, including an unpacked hosting ZIP.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

async function check(browser) {
  const directory = path.resolve(process.argv[2] || 'dist/site');
  const page = await browser.newPage({ locale: 'pl-PL', reducedMotion: 'reduce' });
  const errors = [];
  page.on('pageerror', err => errors.push(err.message));
  page.on('console', msg => { if (msg.type() === 'error') errors.push(msg.text()); });
  page.on('request', req => { if (req.url().startsWith('http')) errors.push(req.url()); });
  await page.goto(pathToFileURL(path.join(directory, 'index.html')).href);
  await page.evaluate(() => document.fonts.ready);
  for (const lang of ['pl', 'en']) {
    assert.equal(await page.locator('html').getAttribute('lang'), lang);
    for (const width of [320, 390, 768, 1024, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      await page.selectOption('#theme', 'tokyo');
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
      await page.locator('[data-id="train"]').click();
      await page.locator('#step').press('Enter');
      assert.equal(await page.locator('.windows').getAttribute('data-held'), 'train');
      await page.click('#step');
      assert.match(await page.textContent('#task'), /Back with|wróciło/);
      await page.click('#step');
    }
    await page.click('#language');
  }
  await page.reload();
  assert.equal(await page.locator('html').getAttribute('data-theme'), 'tokyo');
  await page.click('#screens');
  await page.locator('dialog img:visible').evaluate(img => img.decode());
  await page.locator('.tabs button').last().click();
  await page.locator('dialog img:visible').evaluate(img => img.decode());
  assert.equal(await page.locator('dialog img:visible').getAttribute('src'), 'preview.png');
  await page.keyboard.press('Escape');
  assert.equal(await page.locator('dialog').isVisible(), false);
  await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
  await page.click('#copy');
  assert.equal(await page.evaluate(() => window.getSelection().toString()), await page.textContent('#commands'));
  for (const link of await page.locator('a[download]').all()) {
    const download = page.waitForEvent('download');
    await link.click();
    const file = await download;
    const name = await link.getAttribute('href');
    assert.equal(file.suggestedFilename(), name);
    assert.deepEqual(fs.readFileSync(await file.path()), fs.readFileSync(path.join(directory, name)));
  }
  assert.deepEqual(errors, []);
  console.log('Offline site checks passed');
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN });
  try {
    await check(browser);
  } finally {
    await browser.close();
  }
})().catch(err => {
  console.error(err);
  process.exitCode = 1;
});
