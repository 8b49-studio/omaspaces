import assert from 'node:assert/strict'
const origin = process.env.OMA_TEST_ORIGIN
const stage = process.env.OMA_TEST_STAGE
if (stage === 'save') {
  const agent = await createTaskSpace('Research', {durable:true})
  await agent.page().goto(origin + '/saved/first')
  await agent.page('notes').goto(origin + '/saved/notes')
  const manual = await createTaskSpace('Review', {durable:true})
  await manual.page().goto(origin + '/saved/manual')
  await manual.handOff()
  await assert.rejects(manual.page().snapshot(), /Human has control/)
  await createTaskSpace('Temporary')
} else if (stage === 'resume') {
  const spaces = await listTaskSpaces()
  assert.deepEqual(spaces.map(s => s.name), ['Research', 'Review'])
  assert.ok(spaces.every(s => s.durable && !s.attached && !s.agent))
  const [work, manual] = spaces
  assert.equal(manual.pendingHandoff, "p1")
  assert.equal(work.pendingHandoff, null)
  await assert.rejects(reattachTaskSpace(manual.spaceId), /Human has control/)
  await assert.rejects(useTaskSpace(work.spaceId), /Reattach/)
  const start = performance.now()
  const agent = await reattachTaskSpace(work.spaceId)
  const attach = performance.now()
  assert.deepEqual(await agent.pages(), ['notes','p1'])
  const read = performance.now()
  assert.equal(await agent.page('notes').snapshot(), 'notes|hidden')
  const loaded = performance.now()
  assert.equal(await agent.page('notes').snapshot(), 'notes|hidden')
  const warm = performance.now()
  console.log(JSON.stringify({attach_us:Math.round((attach-start)*1000),
    first_read_us:Math.round((loaded-read)*1000),warm_read_us:Math.round((warm-loaded)*1000)}))
  await assert.rejects(reattachTaskSpace(work.spaceId), /already attached/)
} else {
  assert.equal(stage, 'returned')
  const agent = await taskSpace('Research')
  assert.deepEqual(await agent.snapshots(['p1','notes']), ['first|hidden','notes|hidden'])
  const manual = await reattachTaskSpace((await listTaskSpaces()).find(s=>s.name==='Review').spaceId)
  assert.match(await manual.page().snapshot(), /^manual\|/)
  await assert.rejects(agent.finish({keep:['missing']}), /Unknown page/)
  assert.deepEqual(await agent.pages(), ['notes','p1'])
  await agent.finish({keep:['notes']})
  assert.deepEqual(await agent.pages(), ['notes'])
  await assert.rejects(agent.page().snapshot(), /Unknown page/)
  assert.equal(await agent.page('notes').snapshot(), 'notes|hidden')
  await agent.finish({keep:[]})
  await manual.finish({keep:[]})
  assert.deepEqual(await listTaskSpaces(), [])
}
