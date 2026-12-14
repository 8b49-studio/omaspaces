// Report changes in inspection order, including selections hidden by the search.
export function mountExtensionPicker(container, rows, onSelection) {
  const doc = container.ownerDocument
  const lang = container.closest('[lang]')?.lang ?? doc.documentElement.lang
  const text = /^pl(-|$)/i.test(lang) ? {
    enabled: 'Włączone', disabled: 'Wyłączone',
    search: 'Szukaj rozszerzeń', clear: 'Odznacz wszystko', selected: 'Zaznaczone',
    visible: 'Widoczne', empty: 'Brak rozszerzeń', noMatch: 'Brak pasujących rozszerzeń',
  } : {
    enabled: 'Enabled', disabled: 'Disabled',
    search: 'Search extensions', clear: 'Clear all', selected: 'Selected',
    visible: 'Visible', empty: 'No extensions', noMatch: 'No matching extensions',
  }

  function element(tag, label = '') {
    const node = doc.createElement(tag)
    node.textContent = label
    return node
  }

  const root = element('div')
  root.style.cssText = 'display:grid; gap:.6em; min-width:0; color:var(--fg,CanvasText); background:var(--panel,Canvas)'
  const toolbar = element('div')
  toolbar.style.cssText = 'display:flex; flex-wrap:wrap; gap:.5em'
  const search = element('input')
  search.type = 'search'
  search.placeholder = text.search
  search.setAttribute('aria-label', text.search)
  search.style.cssText = 'flex:1 1 14em; min-width:0; font:inherit'
  const clear = element('button', text.clear)
  clear.type = 'button'
  clear.style.font = 'inherit'
  toolbar.append(search, clear)
  const count = element('output')
  const empty = element('div', rows.length ? text.noMatch : text.empty)
  const heading = element('strong')
  const details = element('details')
  const summary = element('summary')
  const enabled = element('div')
  const disabled = element('div')
  enabled.className = disabled.className = 'extension-grid'
  details.append(summary, disabled)
  const items = rows.map(row => {
    const entry = element('label')
    entry.style.overflowWrap = 'anywhere'
    const box = element('input')
    box.type = 'checkbox'
    entry.append(box, ' ', element('bdi', row.name))
    const group = row.disabled ? disabled : enabled
    group.append(entry)
    return { entry, box, group, id: row.id, key: entry.textContent.toLowerCase() }
  })

  function update(notify) {
    const selected = items.filter(item => item.box.checked)
    const matches = items.filter(item => !item.entry.hidden)
    const active = matches.filter(item => item.group === enabled).length
    const inactive = matches.length - active
    const checked = selected.filter(item => item.group === disabled).length
    heading.textContent = text.enabled + ' (' + active + ')'
    heading.hidden = enabled.hidden = !active
    details.hidden = !inactive
    summary.textContent = text.disabled + ' (' + inactive + ')' +
      (checked ? ' · ' + text.selected + ': ' + checked : '')
    const visible = active + (details.open ? inactive : 0)
    count.textContent = `${text.selected}: ${selected.length} / ${items.length} · ${text.visible}: ${visible}`
    clear.disabled = !selected.length
    empty.hidden = !!matches.length
    if (notify) onSelection(selected.map(item => item.id))
  }

  const events = new AbortController()
  const options = { signal: events.signal }
  search.addEventListener('input', () => {
    const query = search.value.trim().toLowerCase()
    for (const item of items) item.entry.hidden = !item.key.includes(query)

    update(false)
  }, options)
  search.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault()
      const first = enabled.querySelector('label:not([hidden]) input')
      if (first) first.focus()
      else if (!details.hidden) summary.focus()
    }
  }, options)
  details.addEventListener('toggle', () => update(false), options)
  for (const group of [enabled, disabled]) group.addEventListener('change', () => update(true), options)
  clear.addEventListener('click', () => {
    for (const item of items) item.box.checked = false
    update(true)
  }, options)

  toolbar.append(count)
  root.append(toolbar, empty, heading, enabled, details)
  update(false)
  container.append(root)
  return () => {
    events.abort()
    root.remove()
  }
}
