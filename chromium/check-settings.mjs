// Compile the patched template's event handlers and exercise their routing
// against the same proxy shape as the pinned Chromium settings page.
import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import {stripTypeScriptTypes} from 'node:module'

const read = name => readFileSync(new URL(name, import.meta.url), 'utf8')
const methods = read('profile.ts.inc').replace('protected accessor ', 'protected ')
const html = read('profile.html.inc')
const calls = []
const proxy = {
  getInstance() { return this },
  openUrl(url) { calls.push(url) },
  getProfileStatsCount() { calls.push('count') },
}
const page = new Function(
  'loadTimeData', 'ProfileInfoBrowserProxyImpl', 'OpenWindowProxyImpl', 'navigator',
  stripTypeScriptTypes('class Page {\n' + methods + '\n}') + '\nreturn new Page()'
)({getString: key => key === 'omaProfilePath' ? '/fixture/Default' : ''},
  proxy, proxy, {clipboard: {writeText: async path => calls.push(path)}})
assert.deepEqual(calls, [])
for (const [, method] of html.matchAll(/@click="\$\{this\.(\w+)\}"/g)) {
  await page[method]()
}
assert.deepEqual(calls, ['/fixture/Default', 'count', 'chrome://bookmarks/', 'chrome://extensions/'])
