// Exercise the launcher's migration UI with disposable source and destination profiles.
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
function restoreHtml(html, restore) {
  return html.replace(/^(const \{colors:.*? = )(.+)$/m, (_, declaration, json) => {
    const {colors, plan:{from, to, extensions}} = JSON.parse(json)
    const plan = {from, to, extensions, restore, session:{status:'missing'}}
    return declaration + JSON.stringify({colors, rows:[], plan}).replaceAll('<', '\\u003c')
  })
}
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
  for (let i=0; i<9; i++) {
    settings['k'.repeat(31) + String.fromCharCode(97+i)] = {
      ...entry, manifest:{name:'Example extension '+i},
      ...(i===7 ? {state:0} : i===8 ? {disable_reasons:[1]} : {}),
    }
  }
  await writeFile(join(src, 'Preferences'), JSON.stringify({extensions:{settings}}))
  const html = render()
  assert.ok(!html.includes('bookmark.test'))
  browser = await chromium.launch({executablePath:process.env.OMA_CHROMIUM_BIN || '/usr/lib/chromium/chromium'})
  for (const locale of ['en-US', 'pl-PL']) {
    const page = await browser.newPage({locale, viewport:{width:360,height:740}})
    page.setDefaultTimeout(4000)
    const requests = []
    page.on('request', r => requests.push(r.url()))
    page.on('pageerror', e => requests.push(e.message))
    const downloadJson = async (button, filename) => {
      const [file] = await Promise.all([page.waitForEvent('download'), button.click()])
      assert.equal(file.suggestedFilename(), filename)
      return JSON.parse(await readFile(await file.path(), 'utf8'))
    }
    const saveList = page.getByRole('button', {
      name: locale === 'pl-PL' ? 'Zapisz listę (JSON)' : 'Save list (JSON)', exact:true,
    })
    const downloadList = () => downloadJson(saveList, 'omaspaces-extensions.json')
    await page.setContent(html)
    await page.locator('#addons input[type=checkbox]:enabled').first().waitFor()
    assert.equal(await page.evaluate(() => 'omaSelection' in window), false)
    assert.equal(await page.locator('#restore-selected, #cancel-restore').count(), 0)
    assert.equal(await page.locator('#summary b').nth(1).textContent(), '1')
    assert.match(await page.locator('#session').innerText(), /v5/)
    assert.equal(await page.locator('#picker input').count(), 0)
    assert.equal(await page.locator('#summary b').last().textContent(), '10')
    const visible = page.locator('#addons label:visible')
    assert.equal(await visible.count(), 8)
    assert.equal(await page.locator('#addons details label').count(), 2)
    assert.ok(!await saveList.isVisible())
    const notes = page.getByRole('checkbox', {name:'Daily notes'})
    await notes.check()
    assert.deepEqual(await downloadList(), {version:1, extensions:[id]})
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    await page.setViewportSize({width:1150,height:760})
    assert.deepEqual(await visible.first().allInnerTexts().then(a => a.map(x => x.trim())), ['Daily notes'])
    assert.equal(await page.locator('#review a').getAttribute('href'),
      'https://chromewebstore.google.com/detail/' + id)
    assert.equal(await page.locator('#review a').innerText(), 'Daily notes')
    const toggle = page.locator('#addons summary')
    await toggle.press('Enter')
    assert.equal(await visible.count(), 10)
    const disabled = page.getByRole('checkbox', {name:'Example extension 8'})
    assert.ok(!await disabled.isChecked())
    await disabled.check()
    await toggle.click()
    assert.equal(await visible.count(), 8)
    assert.equal(await page.locator('#review a').count(), 2)
    const disabledId = 'k'.repeat(31) + 'i'
    assert.deepEqual(await downloadList(), {version:1, extensions:[id, disabledId]})
    await notes.uncheck()
    assert.deepEqual(await downloadList(), {version:1, extensions:[disabledId]})
    await toggle.click()
    assert.ok(await disabled.isChecked())
    for (const box of await page.locator('#addons input[type=checkbox]').all()) await box.check()
    assert.doesNotMatch(await page.locator('#extensions').innerText(), /[a-p]{32}/)
    assert.ok(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight))
    await page.locator('#addons button').click()
    assert.equal(await page.locator('#review a').count(), 0)
    assert.ok(!await saveList.isVisible())
    await notes.check()
    assert.deepEqual(await downloadList(), {version:1, extensions:[id]})
    await page.goto('about:blank')
    await page.setViewportSize({width:360,height:740})
    await page.setContent(render('--urls', urls))
    await page.locator('#picker input[type=checkbox]').last().check()
    await notes.check()
    assert.deepEqual(await downloadList(), {version:1, extensions:[id]})
    const tokens = await downloadJson(page.locator('#save'), 'omaspaces-tabs.json')
    const rows = JSON.parse(execFileSync(launcher, ['inspect-urls', urls]))
    assert.deepEqual(tokens, [rows[1].token])
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    const pl = locale === 'pl-PL'
    const submit = page.locator('#restore-selected')
    const cancel = page.locator('#cancel-restore')
    await page.goto('about:blank')
    await page.setContent(restoreHtml(html, 'unknown'))
    await notes.check()
    assert.equal(await page.evaluate(() => 'omaSelection' in window), false)
    assert.equal(await page.locator('#review a').innerText(), 'Daily notes')
    assert.deepEqual(await downloadList(), {version:1, extensions:[id]})
    const selection = () => page.evaluate(() => Promise.race([window.omaSelection, 'pending']))
    for (const restore of ['store', 'prompt']) {
      const content = restoreHtml(html, restore)
      const label = restore === 'store'
        ? (pl ? 'Otwórz strony Chrome Web Store' : 'Open Chrome Web Store pages')
        : (pl ? 'Sprawdź prośby o instalację' : 'Review installation prompts')
      for (const abort of [true, false]) {
        await page.goto('about:blank')
        await page.setContent(content)
        assert.ok(await page.evaluate(() => window.omaSelection instanceof Promise))
        assert.equal(await selection(), 'pending')
        assert.equal(await page.locator('#summary').innerText(), src + ' → ' + dst)
        assert.equal(await page.locator('#session, #picker:visible, #save:visible').count(), 0)
        assert.doesNotMatch(await page.locator('body').innerText(), /--urls|[a-p]{32}/)
        assert.equal(await page.locator('#addons :checked').count(), 0)
        assert.ok(await submit.isDisabled())
        assert.equal(await submit.innerText(), label + ' (0)')
        assert.equal(await cancel.innerText(), pl ? 'Anuluj' : 'Cancel')
        if (abort) {
          await cancel.click()
        } else {
          await notes.check()
          assert.equal(await submit.innerText(), label + ' (1)')
          await page.locator('#addons button').click()
          assert.ok(await submit.isDisabled())
          assert.equal(await submit.innerText(), label + ' (0)')
          await toggle.click()
          await disabled.check()
          await toggle.click()
          await notes.check()
          assert.equal(await submit.innerText(), label + ' (2)')
          assert.equal(await page.locator('a').count(), 0)
          assert.ok(!await saveList.isVisible())
          assert.doesNotMatch(await page.locator('body').innerText(), /[a-p]{32}/)
          assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
          assert.equal(await selection(), 'pending')
          await submit.click()
        }
        assert.ok(await submit.isDisabled())
        assert.ok(await cancel.isDisabled())
        assert.deepEqual(await selection(), abort ? [] : [id, disabledId])
      }
    }
    assert.deepEqual(requests, [])
    await page.close()
  }
  console.log('Migration PL/EN, offline downloads, store links, restore selection and cancellation OK')
} finally {
  await browser?.close()
  await rm(dir, {recursive:true, force:true})
}
