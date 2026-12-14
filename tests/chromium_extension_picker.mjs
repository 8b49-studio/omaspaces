// Run with Playwright available locally or via NODE_PATH.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'

const { chromium } = createRequire(import.meta.url)('playwright')
const source = await readFile(new URL('../chromium/extension-picker.mjs', import.meta.url), 'utf8')
const rows = [
  {id: 'a'.repeat(32), name: 'Alpha'},
  {id: 'b'.repeat(32), name: 'Beta <img src="https://invalid.test/">'},
]

const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
  headless: true,
})
try {
  const page = await browser.newPage({ viewport: { width: 360, height: 640 } })
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.route('**/*', route => {
    errors.push(route.request().url())
    return route.abort()
  })
  await page.setContent('<html lang="en"><body><form><span>Keep</span></form></body></html>')
  await page.addScriptTag({ type: 'module', content: source + `
    const form = document.querySelector('form')
    form.onsubmit = event => {
      event.preventDefault()
      throw new Error('Picker submitted its host form')
    }
    window.calls = []
    window.mount = rows => mountExtensionPicker(form, rows, ids => calls.push(ids))
  ` })
  await page.evaluate(rows => { window.cleanup = mount(rows) }, rows)
  const history = () => page.evaluate(() => calls)
  const search = page.getByRole('searchbox', { name: 'Search extensions' })
  const clear = page.getByRole('button', { name: 'Clear all' })
  const boxes = page.getByRole('checkbox')
  const count = page.getByRole('status')
  assert.equal(await boxes.count(), rows.length)
  assert.deepEqual(await boxes.evaluateAll(boxes => boxes.map(box => box.labels[0].textContent.trim())),
    rows.map(row => row.name))
  assert.equal(await page.locator('img').count(), 0)
  assert.ok(await clear.isDisabled())
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await search.fill(rows[0].id)
  assert.equal(await boxes.count(), 0)
  await search.fill(' BETA ')
  await search.press('Enter')
  assert.ok(await page.getByRole('checkbox', { name: /Beta/ }).evaluate(box => box === document.activeElement))
  assert.deepEqual(await history(), [])
  await page.keyboard.press('Space')
  await search.fill('alpha')
  assert.equal(await count.textContent(), 'Selected: 1 / 2 · Visible: 1')
  await search.press('Enter')
  await page.keyboard.press('Space')
  assert.deepEqual(await history(), [[rows[1].id], [rows[0].id, rows[1].id]])
  await search.fill('no results')
  await search.press('Enter')
  assert.ok(await page.getByText('No matching extensions').isVisible())
  await clear.press('Enter')
  assert.deepEqual((await history()).at(-1), [])
  await search.fill('')
  assert.equal(await page.locator(':checked').count(), 0)

  await page.evaluate(rows => {
    window.oldBox = document.querySelector('input[type=checkbox]:enabled')
    cleanup()
    oldBox.click()
    document.querySelector('form').lang = 'pl-PL'
    window.cleanup = mount(rows)
  }, rows)
  assert.equal((await history()).length, 3)
  assert.equal(await boxes.count(), rows.length)
  await page.getByRole('searchbox', { name: 'Szukaj rozszerzeń' }).fill('alpha')
  assert.equal(await boxes.count(), 1)
  assert.ok(await page.getByRole('checkbox', {name:'Alpha', exact:true}).isEnabled())
  await page.evaluate(() => { cleanup(); window.cleanup = mount([]) })
  assert.ok(await page.getByText('Brak rozszerzeń', { exact: true }).isVisible())
  assert.ok(await page.getByRole('button', { name: 'Odznacz wszystko' }).isDisabled())
  await page.evaluate(() => cleanup())
  assert.equal(await page.locator('form').innerText(), 'Keep')
  assert.deepEqual(errors, [])
  console.log('Chromium extension picker passed')
} finally {
  await browser.close()
}
