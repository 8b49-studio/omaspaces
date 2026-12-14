// Exercise the launcher's offline HTML with disposable source and destination profiles.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const { chromium } = createRequire(import.meta.url)('playwright')
const launcher = 'chromium/target/release/omaspaces-chromium'
const dir = await mkdtemp(join(tmpdir(), 'oma-migration-'))
const src = join(dir, 'Source')
const dst = join(dir, 'Destination')
const urls = join(dir, 'urls.txt')
const render = (...args) => execFileSync(launcher, ['plan-migration', src, dst, ...args], {
  encoding: 'utf8', maxBuffer: 8 * 1024 * 1024,
})
let browser
try {
  await mkdir(join(src, 'Sessions_Encrypted'), {recursive: true})
  await mkdir(dst)
  const id = 'a'.repeat(32)
  const entry = {location: 1, from_webstore: true, manifest: {version:'1', name:'Daily notes'}}
  const settings = {[id]: entry}
  const installed = 'b'.repeat(32)
  settings[installed] = {...entry, manifest:{name:'Installed'}}
  for (const [i, patch] of [
    {location:7}, {location:4}, {manifest:{name:'Web app', app:{urls:[]}}},
    {manifest:{name:'Color theme', theme:{}}}, {manifest:{}}, {manifest:{name:'__MSG_title__'}},
    {manifest:{name:'Shared library', export:{}}}, {manifest:{name:'i'.repeat(32)}},
  ].entries()) settings[String.fromCharCode(99+i).repeat(32)] = {...entry, ...patch}
  await writeFile(join(dst, 'Preferences'), JSON.stringify({extensions:{settings:{[installed]:entry}}}))
  await writeFile(join(src, 'Preferences'), JSON.stringify({extensions:{settings}}))
  await writeFile(join(src, 'Sessions_Encrypted', 'Session_17'), Buffer.from([83,78,83,83,5,0,0,0]))
  await writeFile(urls, 'https://example.test/one\nhttps://example.test/two\n')
  const folder = {type:'folder', children:[]}
  const bookmark_bar = {type:'folder', children:[{type:'url', url:'https://bookmark.test/'}]}
  await writeFile(join(src, 'AccountBookmarks'), JSON.stringify({
    version:1, roots:{bookmark_bar, other:folder, synced:folder},
  }))
  const html = render()
  assert.ok(!html.includes('bookmark.test'))
  browser = await chromium.launch({executablePath:process.env.OMA_CHROMIUM_BIN || '/usr/lib/chromium/chromium'})
  for (const locale of ['en-US', 'pl-PL']) {
    const page = await browser.newPage({locale, viewport:{width:360,height:740}})
    page.setDefaultTimeout(4000)
    const requests = []
    page.on('request', r => requests.push(r.url()))
    page.on('pageerror', e => requests.push(e.message))
    await page.setContent(html)
    await page.locator('#addons input[type=checkbox]:enabled').first().waitFor()
    assert.equal(await page.locator('#summary b').nth(1).textContent(), '1')
    assert.match(await page.locator('#session').innerText(), /v5/)
    assert.equal(await page.locator('#picker input').count(), 0)
    assert.equal(await page.locator('#summary b').last().textContent(), '1')
    assert.deepEqual(await page.locator('#addons label').allInnerTexts().then(a => a.map(x => x.trim())), ['Daily notes'])
    assert.ok(!(await page.locator('#addons').innerText()).includes(id))
    await page.locator('#addons input[type=checkbox]:enabled').check()
    assert.equal(await page.locator('#review a').getAttribute('href'),
      'https://chromewebstore.google.com/detail/' + id)
    assert.equal(await page.locator('#review a').innerText(), 'Daily notes')
    await page.goto('about:blank')
    await page.setContent(render('--urls', urls))
    await page.locator('#picker input[type=checkbox]').last().check()
    const download = page.waitForEvent('download')
    await page.locator('#save').click()
    const tokens = JSON.parse(await readFile(await (await download).path(), 'utf8'))
    const rows = JSON.parse(execFileSync(launcher, ['inspect-urls', urls]))
    assert.deepEqual(tokens, [rows[1].token])
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    assert.deepEqual(requests, [])
    await page.close()
  }
  console.log('Migration preview PL/EN, encrypted source, URL selection and store review OK')
} finally {
  await browser?.close()
  await rm(dir, {recursive:true, force:true})
}
