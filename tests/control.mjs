// Run through omaspaces nodejs on a disposable, focused headless Sway output.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
const sway = (...args) => execFileSync('swaymsg', args, {encoding:'utf8'})
const output = JSON.parse(sway('-t','get_outputs'))
assert.equal(output.length,1)
assert.equal(output[0].name,'HEADLESS-1')
const focused = JSON.parse(sway('-t','get_tree'))
function current(node) {
  if(node.focused) return node
  return [...node.nodes,...node.floating_nodes].map(current).find(Boolean)
}
assert.equal(current(focused).name, 'OmaSpaces · '+process.env.OMASPACES_PROFILE)
assert.deepEqual(await listTaskSpaces(),[])
const tasks = []
for(const name of ['One','Two']) {
  const task = await createTaskSpace(name)
  tasks.push(task)
  const p = task.page()
  const url = 'data:text/html,'+encodeURIComponent('<title>'+name+'</title><button>'+name+'</button>')
  await p.goto(url)
  const old = (await p.ax()).split('\n').find(row=>row.includes('button')).split(' ').at(-1)
  await p.goto(url+'%20')
  await assert.rejects(p.click(old),/Stale document/)
  await assert.rejects(p.waitForSelector('nav',{signal:AbortSignal.timeout(30)}),/abort/i)
}
for(let i=0;i<100;i++){
  const t = tasks[i%2]
  const start = performance.now()
  await t.handOff()
  const handed = performance.now()
  await assert.rejects(t.page().click('button'),/Human has control/)
  await assert.rejects(t.waitForControl({timeout:25}),/Still under human control/)
  const other = tasks[1-i%2]
  assert.equal(await other.page().snapshot(),i%2?'One':'Two')
  const resume = t.waitForControl({timeout:2000,interval:10})
  const back = performance.now()
  execFileSync('wtype',['-M','ctrl','-M','shift','-s','20','-k','r','-s','20','-m','shift','-m','ctrl','-s','15'])
  await resume
  assert.equal(await (await useTaskSpace(t.spaceId)).page().snapshot(),i%2?'Two':'One')
  console.log(JSON.stringify({handoff_ms:Math.round(handed-start),return_ms:Math.round(performance.now()-back)}))
}
for(const t of tasks) await t.finish({keep:[]})
assert.deepEqual(await listTaskSpaces(),[])

// Hand over while the test endpoint holds a request open.
const {createServer} = await import('node:http')
const {once} = await import('node:events')
const endpoint = createServer()
endpoint.listen(0,'127.0.0.1')
await once(endpoint, 'listening')
const active = await createTaskSpace('Slow page')
const arrival = once(endpoint, 'request')
const interrupted = assert.rejects(active.page().goto('http://127.0.0.1:'+endpoint.address().port+'/slow'), /Control changed/)
const [, response] = await arrival
await active.handOff()
response.end('Done')
await interrupted
await assert.rejects(active.page().snapshot(), /Human has control/)
execFileSync('wtype',['-M','ctrl','-s','25','-k','w','-s','25','-m','ctrl','-s','25'])
await assert.rejects(useTaskSpace(active.spaceId), /closed or unknown/)
endpoint.closeAllConnections()
endpoint.close()
