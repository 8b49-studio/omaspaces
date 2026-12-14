import {connect} from 'node:net'
import {setTimeout as delay} from 'node:timers/promises'

function call(op, params, {timeout = 30000, signal} = {}) {
  return new Promise((resolve, reject) => {
    signal?.throwIfAborted()
    const request = JSON.stringify({op, ...params}) + '\n'
    const socket = connect({path: process.env.OMASPACES_SOCKET, signal})
    const timer = setTimeout(() => socket.destroy(new Error('Browser timed out')), timeout)
    socket.once('close', () => clearTimeout(timer))
    let data = ''
    socket.setEncoding('utf8')
    socket.on('error', reject)
    socket.on('connect', () => socket.write(request))
    socket.on('data', chunk => { data += chunk })
    socket.on('end', () => {
      try {
        const {result, error} = JSON.parse(data)
        if (error) reject(new Error(error))
        else resolve(result)
      } catch (e) { reject(e) }
    })
  })
}

async function wait(op, params, message, {timeout = 30000, interval = 100, signal} = {}) {
  const end = performance.now() + timeout
  while (performance.now() < end) {
    if (await call(op, params, {timeout: end - performance.now(), signal})) return true
    const remaining = end - performance.now()
    await delay(Math.max(0, Math.min(interval, remaining)), undefined, {signal})
    if (remaining <= interval) break
  }
  throw new Error(message)
}

function task(id) {
  return {
    spaceId: id,
    pages: options => call('pages', {id}, options),
    async snapshots(labels, options) {
      if (!Array.isArray(labels) || !labels.length || labels.length > 4 ||
          labels.some(label => typeof label !== 'string' || !label))
        throw new Error('Expected one to four page labels')
      if (process.env.OMA_BATCH_READS === '1') return call('snapshots', {id, labels}, options)
      return Promise.all(labels.map(label => call('snapshot', {id, label}, options)))
    },
    page(label = 'p1') {
      return {
        label,
        goto: (url, options) => call('goto', {id, label, arg: url}, options),
        snapshot: options => call('snapshot', {id, label}, options),
        ax: options => call('ax', {id, label}, options),
        fill: (arg, value, options) => call('fill', {id, label, arg, value}, options),
        click: (arg, options) => call('click', {id, label, arg}, options),
        waitForSelector: (arg, options) =>
          wait('waitForSelector', {id, label, arg}, 'Selector timed out', options)
      }
    },
    handOff: (label = 'p1', options) => call('handoff', {id, label}, options),
    async waitForControl(options) {
      if (process.env.OMA_CONTROL_EVENTS === '1') {
        const {timeout = 300000, signal} = options
        if (!Number.isInteger(timeout) || timeout < 0 || timeout > 86400000) {
          throw new Error('Expected milliseconds up to 86400000')
        }
        await call('control', {id, waitMs: timeout}, {timeout: timeout + 1000, signal})
      } else {
        await wait('control', {id}, 'Still under human control', {timeout: 300000, ...options})
      }
      return {resumed: true}
    },
    finish({keep, ...options}) {
      if (!Array.isArray(keep) || keep.some(label => typeof label !== 'string')) {
        throw new Error('Expected keep to be an array of page labels')
      }
      return call('finish', {id, keep}, options)
    }
  }
}

const profile = process.env.OMASPACES_PROFILE
Object.assign(globalThis, {
  profiles: async () => [{id: profile, name: profile}],
  listTaskSpaces: options => call('list', {}, options),
  async createTaskSpace(name, {profileId = profile, durable = false, ...options} = {}) {
    if (profileId !== profile) throw new Error('Wrong profile')
    return task(await call('create', {name, durable}, options))
  },
  async taskSpace(name, options = {}) {
    if (typeof name !== 'string' || !name.trim()) throw new Error('Expected a task name')
    if (options.profileId !== undefined && options.profileId !== profile) throw new Error('Wrong profile')
    const matches = (await listTaskSpaces(options)).filter(space => space.name === name)
    if (!matches.length) return createTaskSpace(name, options)
    if (matches.length > 1) throw new Error('Ambiguous task name. Use a task ID')
    return useTaskSpace(matches[0].spaceId, options)
  },
  async useTaskSpace(id, options) {
    await call('control', {id}, options)
    return task(id)
  },
  async reattachTaskSpace(id, options) {
    if (!await call('attach', {id}, options)) throw new Error('Could not reattach task')
    return task(id)
  }
})
if (process.env.OMA_BATCH_READS === '1') {
  globalThis.snapshotTaskPages = async (pages, options) => {
    if (!Array.isArray(pages) || !pages.length || pages.length > 4 ||
        pages.some(p => !Array.isArray(p) || p.length !== 2 ||
          !Number.isSafeInteger(p[0]) || p[0] < 1 || typeof p[1] !== 'string' || !p[1]))
      throw new Error('Expected one to four [task ID, page label] pairs')
    return call('read', {pages}, options)
  }
}
let source = ''
process.stdin.setEncoding('utf8')
for await (const chunk of process.stdin) source += chunk
await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))
