// Exercise the picker in an actual unpacked extension, across two browser
// profiles. Only the JSON file produced by the extension crosses profiles.
import assert from 'node:assert/strict'
import {createHash} from 'node:crypto'
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises'
import {createRequire} from 'node:module'
import {tmpdir} from 'node:os'
import {join} from 'node:path'

const {chromium} = createRequire(import.meta.url)('playwright')
const root = await mkdtemp(join(tmpdir(), 'oma-preferences-ui-'))
const extension = join(root, 'extension')
const packet = join(root, 'transfer.json')
const id = createHash('sha256').update(extension).digest('hex').slice(0, 32)
    .replace(/./g, c => String.fromCharCode(97 + parseInt(c, 16)))

async function profile(name, run) {
  const context = await chromium.launchPersistentContext(join(root, name), {
    executablePath: process.env.OMA_CHROMIUM_BIN || '/usr/lib/chromium/chromium',
    headless: true, chromiumSandbox: true, acceptDownloads: true,
    ignoreDefaultArgs: ['--disable-extensions'],
    args: ['--load-extension=' + extension, '--disable-background-networking'],
  })
  try {
    const page = context.pages()[0]
    page.setDefaultTimeout(5000)
    await page.goto('chrome-extension://' + id + '/options.html')
    const button = name => page.locator('[data-pref="' + name + '"]')
    await button('export').waitFor()
    await run(page, button)
  } finally {
    await context.close()
  }
}

try {
  await mkdir(extension)
  for (const file of ['extension-preferences.mjs', 'preference-picker.mjs']) {
    await copyFile(join('chromium', file), join(extension, file))
  }
  await writeFile(join(extension, 'manifest.json'), JSON.stringify({
    manifest_version:3, name:'Preference fixture', version:'1.0', permissions:['storage'],
    options_page:'options.html',
  }))
  await writeFile(join(extension, 'options.html'),
      '<!doctype html><html lang="en"><body><main></main><script type="module" src="options.mjs"></script></body></html>')
  await writeFile(join(extension, 'options.mjs'), `
    import {extensionPreferences} from './extension-preferences.mjs'
    import {mountPreferencePicker} from './preference-picker.mjs'
    mountPreferencePicker(document.querySelector('main'), extensionPreferences(1, {
      theme:'string', compact:'boolean', zoom:'integer',
    }))
  `)
  await profile('source', async (page, button) => {
    await page.evaluate(() => chrome.storage.local.set({
      theme:'midnight', compact:true, zoom:110, undeclared:'fixture',
    }))
    const [download] = await Promise.all([page.waitForEvent('download'), button('export').click()])
    await download.saveAs(packet)
    assert.deepEqual(JSON.parse(await readFile(packet, 'utf8')), {
      extensionId:id, schemaVersion:1, values:{theme:'midnight', compact:true, zoom:110},
    })
  })
  const read = page => page.evaluate(() => chrome.storage.local.get(null))
  await profile('destination', async (page, button) => {
    await page.evaluate(() => chrome.storage.local.set({theme:'daylight'}))
    async function review() {
      await button('file').setInputFiles(packet)
      await page.locator('[data-pref-key="zoom"]').uncheck()
      assert.equal(await button('overwrite').isChecked(), false)
    }
    await review()
    assert.deepEqual(await read(page), {theme:'daylight'})
    await button('apply').click()
    await page.locator('[data-pref="undo"]:enabled').waitFor()
    assert.deepEqual(await read(page), {theme:'daylight', compact:true})
    await button('undo').click()
    await page.locator('[data-pref="undo"]:disabled').waitFor()
    assert.deepEqual(await read(page), {theme:'daylight'})
    await review()
    await button('overwrite').check()
    await button('apply').click()
    await page.locator('[data-pref="undo"]:enabled').waitFor()
    assert.deepEqual(await read(page), {theme:'midnight', compact:true})
  })
  await profile('destination', async page => {
    assert.deepEqual(await read(page), {theme:'midnight', compact:true})
  })
  console.log('MV3 options page: export, subset, conflict, undo and restart OK')
} finally {
  await rm(root, {recursive:true, force:true})
}
