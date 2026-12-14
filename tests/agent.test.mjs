import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtemp, rm} from 'node:fs/promises'
import {createServer} from 'node:net'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {test} from 'node:test'
import {fileURLToPath} from 'node:url'

async function run(t, script, respond) {
  const dir = await mkdtemp(join(tmpdir(), 'omaspaces-'))
  const path = join(dir, 'socket')
  const requests = []
  const server = createServer(socket => {
    let line = ''
    socket.setEncoding('utf8')
    socket.on('data', chunk => {
      line += chunk
      if (!line.endsWith('\n')) return
      const request = JSON.parse(line)
      requests.push(request)
      const reply = respond(request)
      if (reply) socket.end(JSON.stringify(reply))
    })
  })
  t.after(async () => {
    server.close()
    await rm(dir, {recursive: true, force: true})
  })
  server.listen(path)
  await once(server, 'listening')
  const client = spawn(process.execPath, [fileURLToPath(new URL('../src/agent.mjs', import.meta.url))], {
    env: {...process.env, OMASPACES_SOCKET: path, OMASPACES_PROFILE: 'test'},
    timeout: 5000
  })
  let errors = ''
  client.stderr.on('data', chunk => { errors += chunk })
  client.stdin.end("import assert from 'node:assert/strict'\n" + script)
  const [code] = await once(client, 'close')
  assert.equal(code, 0, errors)
  return requests
}

test('multiple pages, references, durable recovery and selective finish', async t => {
  let polls = 0
  const listing = [{spaceId: 7, name: 'Docs', durable: true, labels: ['p1', 'form'], agent: true, attached: false}]
  const requests = await run(t, `
    await assert.rejects(createTaskSpace('Docs', {profileId: 'other'}), /Wrong profile/)
    const task = await createTaskSpace('Docs', {durable: true})
    const page = task.page('form')
    await page.goto('https://example.org')
    assert.deepEqual(await task.pages(), ['p1', 'form'])
    await page.waitForSelector('input', {interval: 1})
    assert.equal(await page.ax(), 'textbox @1')
    await page.fill('@1', 'Łódź')
    await page.click('#send')
    assert.equal(await page.snapshot(), 'Done')
    await task.handOff('form')
    assert.deepEqual(await listTaskSpaces(), ${JSON.stringify(listing)})
    const restored = await reattachTaskSpace(task.spaceId)
    await restored.finish({keep: ['form']})
  `, ({op}) => {
    if (op === 'waitForSelector') return {result: ++polls === 2}
    return {result: {create: 7, list: listing, pages: listing[0].labels, ax: 'textbox @1', snapshot: 'Done'}[op] ?? true}
  })
  const page = {id: 7, label: 'form'}
  assert.deepEqual(requests, [
    {op: 'create', name: 'Docs', durable: true},
    {op: 'goto', ...page, arg: 'https://example.org'},
    {op: 'pages', id: 7},
    {op: 'waitForSelector', ...page, arg: 'input'},
    {op: 'waitForSelector', ...page, arg: 'input'},
    {op: 'ax', ...page},
    {op: 'fill', ...page, arg: '@1', value: 'Łódź'},
    {op: 'click', ...page, arg: '#send'},
    {op: 'snapshot', ...page},
    {op: 'handoff', ...page},
    {op: 'list'}, {op: 'attach', id: 7}, {op: 'finish', id: 7, keep: ['form']}
  ])
})

test('default task, human control, cancellation and no click retry', async t => {
  let controls = 0
  const requests = await run(t, `
    const task = await createTaskSpace('Test')
    await task.handOff()
    const resumed = await useTaskSpace(task.spaceId)
    const page = resumed.page('p1')
    await assert.rejects(page.snapshot(), /Human has control/)
    await assert.rejects(resumed.waitForControl({timeout: 40}), /Still under human control/)
    assert.deepEqual(await resumed.waitForControl(), {resumed: true})
    await assert.rejects(page.click('@2', {timeout: 25}), /Browser timed out/)
    const controller = new AbortController()
    const pending = page.waitForSelector('button', {signal: controller.signal})
    setTimeout(() => controller.abort(), 30)
    await assert.rejects(pending, {name: 'AbortError'})
    await assert.rejects(page.ax({signal: controller.signal}), {name: 'AbortError'})
    await resumed.finish({keep: []})
  `, ({op}) => {
    if (op === 'control') return {result: ++controls >= 3}
    if (op === 'snapshot') return {error: 'Human has control'}
    if (op === 'click' || op === 'waitForSelector') return
    return {result: op === 'create' ? 8 : true}
  })
  assert.deepEqual(requests[0], {op: 'create', name: 'Test', durable: false})
  assert.deepEqual(requests[1], {op: 'handoff', id: 8, label: 'p1'})
  assert.equal(requests.filter(r => r.op === 'click').length, 1)
  assert.equal(requests.some(r => r.op === 'ax'), false)
  assert.deepEqual(requests.at(-1), {op: 'finish', id: 8, keep: []})
})

test('legacy task lookup requires one unambiguous name in the current profile', async t => {
  const spaces = []
  await run(t, `
    await assert.rejects(taskSpace('Bench', {profileId:'other'}), /Wrong profile/)
    assert.equal((await taskSpace('Bench')).spaceId, 1)
    assert.equal((await taskSpace('Bench')).spaceId, 1)
    await createTaskSpace('Bench')
    await assert.rejects(taskSpace('Bench'), /Ambiguous/)
  `, ({op,name}) => {
    if (op === 'list') return {result: spaces}
    if (op === 'create') return {result: spaces.push({name,spaceId:spaces.length+1})}
    return {result:true}
  })
})

test('snapshot groups retain order on the single-page transport', async t => {
  const calls = await run(t, `
    const task = await createTaskSpace('Group')
    await assert.rejects(task.snapshots([]), /page labels/)
    await assert.rejects(task.snapshots(['a','b','c','d','e']), /page labels/)
    assert.deepEqual(await task.snapshots(['notes','p1']), ['notes','p1'])
  `, ({op,label}) => ({result:op === 'create' ? 3 : label}))
  assert.equal(calls.length, 3)
})
