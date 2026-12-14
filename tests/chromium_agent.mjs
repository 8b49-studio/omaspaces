import assert from 'node:assert/strict'
const origin = process.env.OMA_TEST_ORIGIN
const existing = await listTaskSpaces()
if (!existing.length) {
  const task = await createTaskSpace('Receipt')
  const page = task.page()
  await page.goto(origin + '/js')
  await page.waitForSelector('input')
  const field = (await page.ax()).split('\n').find(line => line.includes('textbox')).trim().split(/\s+/).pop()
  await page.fill(field, 'Łódź')
  await page.click('button')
  assert.equal(await page.snapshot(), 'Łódź|true|hidden')
  const second = task.page('notes')
  await second.goto(origin + '/home')
  assert.deepEqual((await task.pages()).sort(), ['notes','p1'])
  assert.match(await second.snapshot(), /Chromium test/)
  const labels = ['notes', 'p1']
  const expected = [await second.snapshot(), 'Łódź|true|hidden']
  await assert.rejects(task.snapshots(['unknown']), /Unknown page/)
  await assert.rejects(task.snapshots([]), /page labels/)
  const samples = []
  const sequential = []
  for (let i=0; i<50; i++) {
    for (const batch of [i%2===0, i%2!==0]) {
      const start = performance.now()
      const values = batch ? await task.snapshots(labels) : [await second.snapshot(), await page.snapshot()]
      const duration = Math.round(1000*(performance.now()-start))
      assert.deepEqual(values, expected)
      if (batch) samples.push(duration)
      else sequential.push(duration)
    }
  }
  await task.handOff()
  await assert.rejects(task.snapshots(labels), /Human has control/)
  await assert.rejects(second.snapshot(), /Human has control/)
  await assert.rejects(task.finish({keep:[]}), /Human has control/)
  assert.equal((await listTaskSpaces())[0].agent, false)
  console.log(JSON.stringify({js_snapshot_us:samples, js_sequential_us:sequential}))
} else {
  assert.equal(existing.length, 1)
  const task = await taskSpace('Receipt')
  assert.deepEqual(await task.waitForControl({timeout:1000}), {resumed:true})
  assert.equal(await task.page().snapshot(), 'Łódź|true|hidden')
  await task.finish({keep:[]})
  assert.deepEqual(await listTaskSpaces(), [])
}
