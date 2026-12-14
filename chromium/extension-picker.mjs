// Report changes in inspection order, including selections hidden by the search.
export function mountExtensionPicker(container, rows, onSelection) {
  const doc = container.ownerDocument
  const lang = container.closest('[lang]')?.lang ?? doc.documentElement.lang
  const text = /^pl(-|$)/i.test(lang) ? {
    review: 'Wybierz rozszerzenia do ręcznej ponownej instalacji. Wybór niczego nie instaluje.',
    search: 'Szukaj rozszerzeń', clear: 'Odznacz wszystko', selected: 'Zaznaczone',
    visible: 'Widoczne', empty: 'Brak rozszerzeń', noMatch: 'Brak pasujących rozszerzeń',
  } : {
    review: 'Choose extensions for manual reinstallation. Selecting them installs nothing.',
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
  const list = element('div')
  list.style.cssText = 'overflow:auto; max-height:min(45vh, 30em); border:1px solid var(--edge,GrayText); border-radius:.65rem'
  const items = rows.map(row => {
    const entry = element('label')
    entry.style.cssText = 'padding:.5em; overflow-wrap:anywhere'
    const box = element('input')
    box.type = 'checkbox'
    entry.append(box, ' ', element('bdi', row.name))
    list.append(entry)
    return { entry, box, id: row.id, key: entry.textContent.toLowerCase() }
  })

  function update(notify) {
    const selected = items.filter(item => item.box.checked)
    const visible = items.filter(item => !item.entry.hidden).length
    count.textContent = `${text.selected}: ${selected.length} / ${items.length} · ${text.visible}: ${visible}`
    clear.disabled = !selected.length
    list.style.display = visible ? 'grid' : 'none'
    empty.hidden = !!visible
    if (notify) onSelection(selected.map(item => item.id))
  }

  const events = new AbortController()
  const options = { signal: events.signal }
  search.addEventListener('input', () => {
    const query = search.value.trim().toLowerCase()
    for (const item of items) item.entry.hidden = !item.key.includes(query)
    list.scrollTop = 0
    update(false)
  }, options)
  search.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault()
      items.find(item => !item.entry.hidden)?.box.focus()
    }
  }, options)
  list.addEventListener('change', () => update(true), options)
  clear.addEventListener('click', () => {
    for (const item of items) item.box.checked = false
    update(true)
  }, options)

  root.append(element('div', text.review), toolbar, count, empty, list)
  update(false)
  container.append(root)
  return () => {
    events.abort()
    root.remove()
  }
}
