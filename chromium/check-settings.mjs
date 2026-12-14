// Compile the patched template's event handlers and exercise their routing
// against the same proxy shape as the pinned Chromium settings page.
import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import {stripTypeScriptTypes} from 'node:module'

const read = name => readFileSync(new URL(name, import.meta.url), 'utf8')
const methods = read('profile.ts.inc').replace('protected accessor ', 'protected ')
const html = read('profile.html.inc')
const calls = []
const launches = []
let reply
function sendWithPromise(...args) {
  launches.push(args)
  reply = Promise.withResolvers()
  return reply.promise
}
const proxy = {
  getInstance() { return this },
  openUrl(url) { calls.push(url) },
  getProfileStatsCount() { calls.push('count') },
}
const page = new Function(
  'loadTimeData', 'ProfileInfoBrowserProxyImpl', 'OpenWindowProxyImpl', 'navigator',
  'sendWithPromise',
  stripTypeScriptTypes('class Page {\n' + methods + '\n}') + '\nreturn new Page()'
)({getString: key => key === 'omaProfilePath' ? '/fixture/Default' : ''},
  proxy, proxy, {clipboard: {writeText: async path => calls.push(path)}}, sendWithPromise)
assert.deepEqual(calls, [])
let importClick
const row = {disabled: false, subLabel: ''}
for (const [tag, method] of html.matchAll(/<[^>]*@click="\$\{this\.(\w+)\}"[^>]*>/g)) {
  if (tag.includes('id="oma-import-extensions"')) {
    assert.match(tag, /label="Import extensions"/)
    importClick = () => page[method]({currentTarget: row})
  } else {
    await page[method]()
  }
}
assert.deepEqual(calls, ['/fixture/Default', 'count', 'chrome://bookmarks/', 'chrome://extensions/'])
assert.ok(importClick, 'Missing Import extensions action')
assert.deepEqual(launches, [])
for (const result of [false, 'rejected', true]) {
  const pending = importClick()
  assert.equal(row.disabled, true)
  assert.match(row.subLabel, /Opening/)
  const duplicate = importClick()
  assert.deepEqual(launches.splice(0), [['omaImportExtensions']])
  if (result === 'rejected') reply.reject(new Error('unavailable'))
  else reply.resolve(result)
  await Promise.all([pending, duplicate])
  assert.equal(row.disabled, false)
  assert.match(row.subLabel, result === true ? /Choose a source profile/ : /unavailable/)
}
