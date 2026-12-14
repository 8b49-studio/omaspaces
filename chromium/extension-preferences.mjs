// Bundle in a cooperating MV3 extension with the storage permission.
// Serialize writes in the extension. Keep the undo receipt in the target profile.
export function extensionPreferences(schemaVersion, fields) {
  const extensionId = chrome.runtime.id
  const storage = chrome.storage.local
  const types = new Map(Object.entries(fields))
  if (!Number.isSafeInteger(schemaVersion) || schemaVersion < 1 || !types.size ||
      [...types].some(([key, type]) => !key || key === '__proto__' ||
        !['boolean', 'string', 'integer'].includes(type))) {
    throw new TypeError('Invalid preference schema')
  }

  function supported(key, value) {
    switch (types.get(key)) {
      case 'boolean': return typeof value === 'boolean'
      case 'integer': return Number.isSafeInteger(value)
      case 'string': return typeof value === 'string' && value.length <= 4096
      default: return false
    }
  }

  function entries(packet) {
    if (packet?.extensionId !== extensionId || packet.schemaVersion !== schemaVersion ||
        !packet.values || typeof packet.values !== 'object' || Array.isArray(packet.values)) {
      throw new TypeError('Incompatible preferences')
    }
    const items = Object.entries(packet.values).filter(([key]) => types.has(key))
    if (items.some(([key, value]) => !supported(key, value))) {
      throw new TypeError('Invalid preference value')
    }
    return items
  }

  async function snapshot() {
    const local = await storage.get([...types.keys()])
    const values = Object.fromEntries(Object.entries(local).filter(([k, v]) => supported(k, v)))
    return { extensionId, schemaVersion, values }
  }

  async function preview(packet) {
    const items = entries(packet)
    const local = await storage.get(items.map(([key]) => key))
    return items.map(([key, incoming]) => {
      if (!Object.hasOwn(local, key)) return { key, incoming, status: 'new' }
      const current = local[key]
      if (!supported(key, current)) throw new TypeError('Unsupported local preference')
      return { key, current, incoming, status: current === incoming ? 'same' : 'conflict' }
    })
  }

  async function apply(packet, policy) {
    if (policy !== 'keep' && policy !== 'replace') throw new TypeError('Choose keep or replace')
    const changes = (await preview(packet)).filter(({ status }) =>
      status === 'new' || (status === 'conflict' && policy === 'replace'))
    if (changes.length) {
      await storage.set(Object.fromEntries(changes.map(c => [c.key, c.incoming])))
    }
    return { extensionId, schemaVersion, changes }
  }

  async function rollback(receipt) {
    if (receipt?.extensionId !== extensionId || receipt.schemaVersion !== schemaVersion ||
        !Array.isArray(receipt.changes)) throw new TypeError('Invalid undo receipt')
    const keys = new Set()
    for (const { key, status, current, incoming } of receipt.changes) {
      if (keys.has(key) || !supported(key, incoming) ||
          !(status === 'new' || (status === 'conflict' && supported(key, current)))) {
        throw new TypeError('Invalid undo change')
      }
      keys.add(key)
    }
    const local = await storage.get([...keys])
    const restore = []
    const remove = []
    for (const { key, status, current, incoming } of receipt.changes) {
      if (status === 'new' ? !Object.hasOwn(local, key) : local[key] === current) continue
      if (local[key] !== incoming) throw new Error('Preference changed after import')
      if (status === 'new') remove.push(key)
      else restore.push([key, current])
    }
    if (restore.length) await storage.set(Object.fromEntries(restore))
    if (remove.length) await storage.remove(remove)
  }

  return { snapshot, preview, apply, rollback }
}
