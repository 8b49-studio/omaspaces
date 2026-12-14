// Run with Playwright available locally or via NODE_PATH.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'

const { chromium } = createRequire(import.meta.url)('playwright')
const source = await readFile(new URL('../chromium/tab-picker.mjs', import.meta.url), 'utf8')
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || '/usr/bin/chromium',
  headless: true,
})
try {
  const page = await browser.newPage({ viewport: { width: 360, height: 640 } })
  page.setDefaultTimeout(5000)
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.route('**/*', route => route.abort())
  await page.setContent('<html lang="en"><body><form><span>Keep</span></form></body></html>')
  await page.evaluate(async code => {
    const url = URL.createObjectURL(new Blob([code], { type: 'text/javascript' }))
    const { mountTabPicker } = await import(url)
    URL.revokeObjectURL(url)
    const form = document.querySelector('form')
    form.onsubmit = event => {
      event.preventDefault()
      throw new Error('Picker submitted its host form')
    }
    window.calls = []
    window.mount = rows => mountTabPicker(form, rows, tokens => calls.push(tokens))
    window.cleanup = mount(Array.from({ length: 1000 }, (_, i) => ({
      window: i < 500 ? 1 : 2,
      index: i % 500,
      url: 'https://example.test/' + ([2, 502].includes(i) ? 'Same' : i),
      token: 'opaque-' + i,
    })))
  }, source)

  const search = page.getByRole('searchbox', { name: 'Search tab URLs' })
  const select = page.getByRole('button', { name: 'Select visible' })
  const clear = page.getByRole('button', { name: 'Clear all' })
  const count = page.getByRole('status')
  const history = () => page.evaluate(() => calls)
  assert.equal(await count.textContent(), 'Selected: 0 / 1000 · Visible: 1000')
  const boxes = page.locator('input[type=checkbox]')
  const next = page.getByRole('button', { name: 'Next page' })
  const previous = page.getByRole('button', { name: 'Previous page' })
  assert.equal(await boxes.count(), 50)
  assert.ok(await previous.isDisabled())
  await next.press('Enter')
  assert.ok(await boxes.first().evaluate(box => box === document.activeElement))
  await page.keyboard.press('Space')
  assert.deepEqual(await history(), [['opaque-50']])
  await previous.click()
  assert.ok(await boxes.first().evaluate(box => !box.checked))
  await next.click()
  assert.ok(await boxes.first().isChecked())
  await search.fill('/1')
  assert.equal(await count.textContent(), 'Selected: 1 / 1000 · Visible: 111')
  assert.ok(await previous.isDisabled())
  await next.click()
  await next.click()
  assert.equal(await boxes.count(), 11)
  assert.ok(await next.isDisabled())
  await select.click()
  const matching = Array.from({ length: 1000 }, (_, i) => i)
    .filter(i => i === 50 || String(i).startsWith('1')).map(i => 'opaque-' + i)
  assert.deepEqual(await history(), [['opaque-50'], matching])
  await search.press('Enter')
  assert.ok(await previous.isDisabled())
  assert.ok(await boxes.first().isChecked())
  await page.keyboard.press('Space')
  assert.deepEqual((await history()).at(-1), matching.slice(1))
  await clear.click()
  assert.deepEqual((await history()).at(-1), [])
  await page.evaluate(() => { calls.length = 0 })
  assert.ok(await clear.isDisabled())
  await search.fill('/999')
  await search.press('Enter')
  await page.keyboard.press('Space')
  assert.deepEqual(await history(), [['opaque-999']])
  await search.fill(' SAME ')
  assert.equal(await page.getByRole('checkbox').count(), 2)
  await select.click()
  assert.ok(await select.isDisabled())
  assert.deepEqual(await history(), [['opaque-999'], ['opaque-2', 'opaque-502', 'opaque-999']])
  await page.getByRole('checkbox', { name: /Window 1 · Tab 3 / }).uncheck()
  assert.deepEqual((await history()).at(-1), ['opaque-502', 'opaque-999'])
  await search.fill('missing')
  assert.ok(await page.getByText('No matching tabs').isVisible())
  assert.ok(await select.isDisabled())
  assert.equal(await count.textContent(), 'Selected: 2 / 1000 · Visible: 0')
  await clear.click()
  assert.deepEqual((await history()).at(-1), [])
  await search.fill('')
  await select.click()
  assert.deepEqual((await history()).at(-1), Array.from({ length: 1000 }, (_, i) => 'opaque-' + i))

  await page.evaluate(() => {
    const old = document.querySelector('input[type=checkbox]')
    cleanup()
    cleanup()
    old.dispatchEvent(new Event('change', { bubbles: true }))
    document.querySelector('form').lang = 'pl-PL'
    window.cleanup = mount([])
  })
  assert.equal((await history()).length, 5)
  assert.ok(await page.getByText('Brak kart').isVisible())
  assert.ok(await page.getByRole('button', { name: 'Zaznacz widoczne' }).isDisabled())
  await page.evaluate(() => {
    cleanup()
    window.cleanup = mount([{ window: 4, index: 0, url: '<img src=x>' + 'a'.repeat(500), token: 'test' }])
  })
  assert.ok(await page.getByRole('searchbox', { name: 'Szukaj w adresach kart' }).isVisible())
  assert.equal(await page.locator('img').count(), 0)
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await page.getByText('<img src=x>').click()
  assert.equal(await count.textContent(), 'Zaznaczone: 1 / 1 · Widoczne: 1')
  assert.deepEqual((await history()).at(-1), ['test'])
  await page.evaluate(() => {
    cleanup()
    window.cleanup = mount(Array.from({ length: 51 }, (_, index) => ({
      window: 1, index, url: 'https://example.test/' + index, token: String(index),
    })))
  })
  await page.getByRole('button', { name: 'Następna strona' }).click()
  assert.ok(await page.getByText('Strona 2 / 2').isVisible())
  assert.equal(await boxes.count(), 1)
  await page.getByRole('button', { name: 'Poprzednia strona' }).click()
  assert.equal(await boxes.count(), 50)
  await page.evaluate(() => cleanup())
  assert.equal(await page.locator('form').innerHTML(), '<span>Keep</span>')
  if (process.argv.length > 2) {
    const [, , launcher, profile, selection] = process.argv
    const html = execFileSync(launcher, ['pick-tabs', profile], { encoding: 'utf8' })
    await page.setContent(html)
    const save = page.locator('#save')
    assert.ok(await save.isDisabled())
    await page.getByRole('checkbox', { name: /saved\/notes/ }).check()
    await page.getByRole('checkbox', { name: /saved\/first/ }).check()
    const download = page.waitForEvent('download')
    await save.click()
    await (await download).saveAs(selection)
    const rows = JSON.parse(execFileSync(launcher, ['inspect-tabs', profile]))
    assert.deepEqual(JSON.parse(await readFile(selection, 'utf8')), rows.slice(0, 2).map(r => r.token))
    console.log('Launcher selection download OK')
  }
  assert.deepEqual(errors, [])
  console.log('Tab picker passed in headless Chromium', browser.version())
} finally {
  await browser.close()
}
