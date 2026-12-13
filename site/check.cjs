// Run against a built site, including an unpacked hosting ZIP.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const directory = path.resolve(process.argv[2] || 'dist/site');
const index = pathToFileURL(path.join(directory, 'index.html')).href;

async function checkDownloads(page) {
  const version = await page.innerText('.version');
  assert.match(version, /^v\d+\.\d+\.\d+$/);
  const archive = 'omaspaces-' + version.slice(1) + '.tar.gz';
  assert.equal(await page.getAttribute('#install a[download]', 'href'), archive);
  assert.ok((await page.innerText('#commands')).includes('tar -xzf ' + archive));
  const links = await page.locator('a[download]').all();
  assert.equal(links.length, 2);
  for (const link of links) {
    const download = page.waitForEvent('download');
    await link.click();
    const file = await download;
    assert.equal(file.suggestedFilename(), archive);
    assert.equal(await link.getAttribute('href'), archive);
    const hash = createHash('sha256').update(fs.readFileSync(await file.path())).digest('hex');
    assert.equal(fs.readFileSync(path.join(directory, 'SHA256SUMS'), 'utf8'), hash + '  ./' + archive + '\n');
  }
}

async function check(browser) {
  const page = await browser.newPage({ locale: 'pl-PL', reducedMotion: 'reduce' });
  const errors = [];
  page.on('pageerror', err => errors.push(err.message));
  page.on('console', msg => { if (msg.type() === 'error') errors.push(msg.text()); });
  page.on('request', req => { if (req.url().startsWith('http')) errors.push(req.url()); });
  await page.goto(index);
  await page.evaluate(() => document.fonts.ready);
  assert.equal(await page.getAttribute('link[rel=canonical]', 'href'), 'https://omaspaces.8b49.cc');
  assert.equal(await page.getAttribute('header .maker', 'href'), 'https://8b49.cc');
  assert.equal(await page.getAttribute('header .source', 'href'), 'https://github.com/8b49-studio/omaspaces');
  const step = page.locator('#step');
  const train = page.locator('[data-id=train]');
  const preview = train.locator('.window');
  for (const lang of ['pl', 'en']) {
    assert.equal(await page.locator('html').getAttribute('lang'), lang);
    const pl = lang === 'pl';
    for (const width of [320, 390, 768, 1024, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      await page.selectOption('#theme', 'tokyo');
      await train.click();
      assert.equal(await step.innerText(), pl ? 'Przejmij' : 'Take control');
      const before = await preview.boundingBox();
      assert.ok((await step.boundingBox()).y < before.y);
      await step.press('Enter');
      assert.equal(await step.innerText(), pl ? 'Oddaj agentowi' : 'Hand to agent');
      assert.ok((await preview.boundingBox()).width > before.width);
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
      await step.click();
      assert.equal(await page.innerText('#task'), pl ? 'Agent pracuje' : 'Agent working');
      assert.match(await page.innerText('#detail'), pl ? /tej samej karcie/ : /same tab/);
      assert.equal(await page.evaluate(() => document.getAnimations().length), 0);
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    }
    await checkDownloads(page);
    await page.click('#language');
  }
  await page.click('[data-id=code]');
  await step.click();
  await page.click('[data-id=report]');
  assert.equal(await step.innerText(), 'Pokaż raport');
  await step.click();
  assert.equal(await step.innerText(), 'Przegląd');
  await step.click();
  await page.click('[data-id=code]');
  assert.equal(await step.innerText(), 'Oddaj agentowi');
  await page.click('#language');
  assert.equal(await step.innerText(), 'Hand to agent');
  await page.reload();
  assert.equal(await page.locator('html').getAttribute('lang'), 'en');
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
  assert.deepEqual(errors, []);
  await page.close();
  console.log('Offline site, keyboard, reduced motion and download checks passed');
}

async function checkTouch(browser) {
  const page = await browser.newPage({
    locale: 'en', viewport: { width: 390, height: 844 },
    isMobile: true, hasTouch: true, reducedMotion: 'no-preference'
  });
  await page.goto(index);
  await page.evaluate(() => document.fonts.ready);
  const step = page.locator('#step');
  const box = await step.boundingBox();
  assert.ok(box.y + box.height <= 844);
  assert.equal(await page.innerText('#task'), 'Agent waiting');
  await step.tap();
  assert.equal(await step.innerText(), 'Hand to agent');
  await step.tap();
  assert.equal(await step.innerText(), 'Take control');
  const moving = () => page.locator('#demo').evaluate(demo => demo.getAnimations({ subtree: true }).some(animation =>
    animation.playState === 'running' && animation.effect.getTiming().iterations === Infinity));
  assert.ok(await moving());
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal(await moving(), false);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  assert.ok(await moving());
  await step.tap();
  assert.equal(await moving(), false);
  assert.equal(await page.innerText('#task'), 'You have control');
  await page.close();
  console.log('Mobile touch, handback and motion preference changes passed');
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN });
  try {
    await check(browser);
    await checkTouch(browser);
  } finally {
    await browser.close();
  }
})().catch(err => {
  console.error(err);
  process.exitCode = 1;
});
