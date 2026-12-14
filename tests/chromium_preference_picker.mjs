// Run with Playwright available locally or via NODE_PATH.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'

const { chromium } = createRequire(import.meta.url)('playwright')
const source = name => readFile(new URL('../chromium/' + name + '.mjs', import.meta.url), 'utf8')
const extensionId = 'a'.repeat(32)
const original = { theme: 'local-secret', size: 12, token: 'private' }
const packet = {
  extensionId, schemaVersion: 1,
  values: { theme: 'incoming-secret', compact: false, size: 12, extra: 7, token: 'excluded' },
}
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
  headless: true,
})
try {
  const page = await browser.newPage({ viewport: { width: 320, height: 640 }, offline: true })
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.route('**/*', route => {
    errors.push(route.request().url())
    return route.abort()
  })
  await page.setContent('<html lang="en"><body><form><span>Keep</span></form></body></html>')
  await page.evaluate(({ original, extensionId }) => {
    window.local = original
    window.extensionId = extensionId
  }, { original, extensionId })
  await page.addScriptTag({ type: 'module', content: `
    const chrome = {
      runtime: { id: window.extensionId },
      storage: { local: {
        async get(keys) {
          return Object.fromEntries(keys.filter(k => Object.hasOwn(local, k)).map(k => [k, local[k]]))
        },
        async set(values) { Object.assign(local, values) },
        async remove(keys) { for (const key of keys) delete local[key] },
      } },
    }
    ${await source('extension-preferences')}
    ${await source('preference-picker')}
    const adapter = extensionPreferences(1, {
      theme: 'string', compact: 'boolean', size: 'integer', extra: 'integer',
    })
    const form = document.querySelector('form')
    form.onsubmit = event => {
      event.preventDefault()
      throw new Error('Picker submitted its host form')
    }
    window.mount = () => mountPreferencePicker(form, adapter)
    window.cleanup = mount()
  ` })

  const control = name => page.locator('[data-pref="' + name + '"]')
  const key = name => page.locator('[data-pref-key="' + name + '"]')
  const stored = () => page.evaluate(() => local)
  const input = data => ({
    name: 'sensitive-name.json', mimeType: 'application/json',
    buffer: Buffer.from(typeof data === 'string' ? data : JSON.stringify(data)),
  })
  const load = async data => {
    await control('file').setInputFiles(input(data))
    await page.locator('fieldset:enabled').waitFor()
  }
  async function checkPrivacy() {
    const html = await page.locator('form').innerHTML()
    for (const secret of [extensionId, 'local-secret', 'incoming-secret', 'token', 'excluded',
      'sensitive-name', 'fakepath', '/private/']) assert.ok(!html.includes(secret), secret)
    assert.equal(await control('file').inputValue(), '')
  }

  assert.ok(await control('apply').isDisabled())
  assert.ok(await control('undo').isDisabled())
  const downloading = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export JSON' }).click()
  const download = await downloading
  assert.equal(download.suggestedFilename(), 'preferences.json')
  assert.deepEqual(JSON.parse(await readFile(await download.path(), 'utf8')), {
    extensionId, schemaVersion: 1, values: { theme: original.theme, size: 12 },
  })

  const choosing = page.waitForEvent('filechooser')
  await control('import').click()
  await (await choosing).setFiles(input(packet))
  await page.getByRole('checkbox', { name: /theme · conflict/ }).waitFor()
  assert.ok(await key('size').isDisabled())
  assert.ok(await key('compact').isChecked())
  assert.ok(!await control('overwrite').isChecked())
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await checkPrivacy()
  await key('extra').uncheck()
  await key('compact').uncheck()
  assert.ok(await control('apply').isDisabled())
  await key('compact').check()
  assert.deepEqual(await stored(), original)
  await control('apply').click()
  const kept = { ...original, compact: false }
  assert.deepEqual(await stored(), kept)
  assert.ok(await control('undo').isEnabled())
  assert.equal(await control('preview').innerText(), '')

  await load(packet)
  await control('overwrite').check()
  await key('extra').uncheck()
  assert.deepEqual(await stored(), kept)
  await control('apply').click()
  assert.deepEqual(await stored(), { ...kept, theme: packet.values.theme })
  await page.evaluate(() => { local.theme = 'later' })
  await control('undo').click()
  assert.deepEqual(await stored(), { ...kept, theme: 'later' })
  assert.ok(await control('undo').isEnabled())
  assert.match(await control('status').innerText(), /failed/)
  await page.evaluate(theme => { local.theme = theme }, packet.values.theme)
  await control('undo').click()
  assert.deepEqual(await stored(), kept)
  await control('undo').click()
  assert.deepEqual(await stored(), original)
  assert.ok(await control('undo').isDisabled())

  for (const invalid of ['{/private/', { ...packet, extensionId: 'other' },
    { ...packet, values: { size: 'wrong type' } }]) {
    await load(packet)
    assert.ok(!await control('overwrite').isChecked())
    await control('overwrite').check()
    await load(invalid)
    assert.match(await control('status').innerText(), /Cannot read/)
    assert.ok(await control('apply').isDisabled())
    assert.equal(await control('preview').innerText(), '')
    await checkPrivacy()
  }
  await page.evaluate(() => {
    cleanup()
    document.querySelector('form').lang = 'pl-PL'
    window.cleanup = mount()
  })
  await load({ ...packet, values: { token: 'excluded' } })
  assert.equal(await control('status').innerText(), 'Brak pasujących ustawień.')
  assert.ok(await control('apply').isDisabled())
  await load(packet)
  assert.ok(await page.getByRole('checkbox', { name: /theme · konflikt/ }).isVisible())
  assert.ok(await page.getByRole('button', { name: 'Zastosuj wybrane' }).isEnabled())
  assert.deepEqual(await stored(), original)
  await page.evaluate(() => {
    const oldApply = document.querySelector('[data-pref="apply"]')
    cleanup()
    oldApply.click()
  })
  assert.equal(await page.locator('form').innerText(), 'Keep')
  assert.deepEqual(await stored(), original)
  assert.deepEqual(errors, [])
  console.log('Chromium preference picker passed: export, preview, keep, subset, replace, undo, PL/EN')
} finally {
  await browser.close()
}
