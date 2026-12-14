// Run with Playwright available locally or via NODE_PATH.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'

const { chromium } = createRequire(import.meta.url)('playwright')
const source = await readFile(new URL('../chromium/extension-picker.mjs', import.meta.url), 'utf8')
const rows = [
  ['Managed', 'skip-managed', 'managed'],
  ['Alpha', 'not-installed', 'store'],
  ['Local', 'skip-unpacked', 'unpacked'],
  ['Other', 'skip-other', 'other'],
  ['Versions', 'version-mismatch', 'store'],
  ['Missing', 'version-missing', 'store'],
  ['Conflict', 'conflict', 'store'],
  ['Empty', 'no-data', 'store'],
  ['Ready', 'ready', 'store'],
  ['Beta <img src="https://invalid.test/">', 'not-installed', 'store'],
  ['Non-store', 'not-installed', 'other'],
  [null, 'unknown', 'store'],
].map(([name, status, source], i) => ({
  id: String.fromCharCode(97 + i).repeat(32), name, status, source,
  sourceVersion: status === 'version-missing' ? null : '1.2',
  destinationVersion: status === 'not-installed' ? null : status === 'version-mismatch' ? '2.3' : '1.2',
  conflicts: ['conflict', 'not-installed'].includes(status) ? ['IndexedDB'] : [],
}))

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
  for (const [i, row] of rows.entries()) {
    assert.equal(await boxes.nth(i).isEnabled(), [1, 9].includes(i), row.id)
    assert.equal(await boxes.nth(i).isChecked(), false)
  }
  assert.ok(await page.getByRole('checkbox', {
    name: /Alpha.*Source version: 1.2.*Data conflicts: IndexedDB/,
  }).isEnabled())
  assert.equal(await page.locator('img').count(), 0)
  assert.ok(await clear.isDisabled())
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  const report = await page.locator('form').innerText()
  for (const value of ['Source version: 1.2 · Destination version: 2.3', 'Source version: —',
    'Data conflicts: IndexedDB', 'Unknown status', rows[9].name, rows[11].id]) {
    assert.ok(report.includes(value), value)
  }
  await search.fill(' BETA ')
  await search.press('Enter')
  assert.ok(await page.getByRole('checkbox', { name: /Beta/ }).evaluate(box => box === document.activeElement))
  assert.deepEqual(await history(), [])
  await page.keyboard.press('Space')
  await search.fill(rows[1].id)
  assert.equal(await count.textContent(), 'Selected: 1 / 2 · Visible: 1')
  await search.press('Enter')
  await page.keyboard.press('Space')
  assert.deepEqual(await history(), [[rows[9].id], [rows[1].id, rows[9].id]])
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
  const polish = await page.locator('form').innerText()
  for (const value of ['Brak w profilu docelowym', 'Pominięto rozszerzenie zarządzane',
    'Pominięto rozszerzenie rozpakowane', 'Pominięto inne źródło', 'Różne wersje',
    'Brak informacji o wersji', 'Konflikt danych', 'Brak danych źródłowych',
    'Gotowe do przeniesienia danych', 'Konflikty danych: IndexedDB', 'Wersja docelowa: 2.3']) {
    assert.ok(polish.includes(value), value)
  }
  await page.getByRole('searchbox', { name: 'Szukaj rozszerzeń' }).fill('RÓŻNE')
  assert.equal(await boxes.count(), 1)
  assert.ok(await boxes.first().isDisabled())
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
