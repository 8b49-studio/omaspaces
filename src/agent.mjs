import {connect} from 'node:net'
import {setTimeout as delay} from 'node:timers/promises'

function call(op, params = {}) {
  return new Promise((resolve, reject) => {
    const socket = connect(process.env.OMASPACES_SOCKET)
    let data = ''
    socket.setEncoding('utf8')
    socket.setTimeout(30000, () => socket.destroy(new Error('Browser timed out')))
    socket.on('error', reject)
    socket.on('connect', () => socket.write(JSON.stringify({op, ...params}) + '\n'))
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

function task(id) {
  const page = {
    label: 'p1',
    goto: url => call('goto', {id, arg: url}),
    snapshot: () => call('snapshot', {id}),
    click: selector => call('click', {id, arg: selector})
  }
  return {
    spaceId: id,
    page(label) {
      if (label !== 'p1') throw new Error('Only p1 is available')
      return page
    },
    handOff: () => call('handoff', {id}),
    async waitForControl({timeout = 300000, interval = 100} = {}) {
      const end = performance.now() + timeout
      while (!await call('control', {id})) {
        if (performance.now() >= end) throw new Error('Still under human control')
        await delay(Math.min(interval, end - performance.now()))
      }
      return {resumed: true}
    },
    finish({keep}) {
      if (!Array.isArray(keep) || keep.some(label => label !== 'p1')) throw new Error('Expected keep: [] or ["p1"]')
      if (!keep.length) return call('finish', {id})
    }
  }
}

const profile = process.env.OMASPACES_PROFILE
Object.assign(globalThis, {
  profiles: async () => [{id: profile, name: profile}],
  async createTaskSpace(name, {profileId = profile} = {}) {
    if (profileId !== profile) throw new Error('Wrong profile')
    return task(await call('create', {name}))
  },
  async useTaskSpace(id) {
    await call('control', {id})
    return task(id)
  }
})
let source = ''
process.stdin.setEncoding('utf8')
for await (const chunk of process.stdin) source += chunk
await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'))
