// Start empty. Report changes in inspect-tabs order, including filtered-out selections.
export function mountTabPicker(container, rows, onSelection) {
  const doc = container.ownerDocument
  const lang = container.closest('[lang]')?.lang ?? doc.documentElement.lang
  const text = /^pl(-|$)/i.test(lang) ? {
    search: 'Szukaj w adresach kart', select: 'Zaznacz widoczne', clear: 'Odznacz wszystko',
    selected: 'Zaznaczone', visible: 'Widoczne', window: 'Okno', tab: 'Karta',
    empty: 'Brak kart', noMatch: 'Brak pasujących kart',
  } : {
    search: 'Search tab URLs', select: 'Select visible', clear: 'Clear all',
    selected: 'Selected', visible: 'Visible', window: 'Window', tab: 'Tab',
    empty: 'No tabs', noMatch: 'No matching tabs',
  }

  function element(tag, label = '') {
    const node = doc.createElement(tag)
    node.textContent = label
    return node
  }

  const root = element('div')
  root.style.cssText = 'display:grid; gap:.6em; min-width:0; color:CanvasText; background:Canvas'
  const toolbar = element('div')
  toolbar.style.cssText = 'display:flex; flex-wrap:wrap; gap:.5em'
  const search = element('input')
  search.type = 'search'
  search.placeholder = text.search
  search.setAttribute('aria-label', text.search)
  search.style.cssText = 'flex:1 1 14em; min-width:0; font:inherit'
  const select = element('button', text.select)
  const clear = element('button', text.clear)
  for (const button of [select, clear]) {
    button.type = 'button'
    button.style.font = 'inherit'
  }
  toolbar.append(search, select, clear)
  const count = element('output')
  const list = element('div')
  list.style.cssText = 'overflow:auto; max-height:min(45vh, 30em); border:1px solid GrayText'
  const empty = element('div', rows.length ? text.noMatch : text.empty)
  const items = rows.map(({ window, index, url, token }) => {
    const label = element('label')
    label.style.cssText = 'padding:.4em; align-items:center; gap:.6em; cursor:pointer'
    const box = element('input')
    box.type = 'checkbox'
    const position = element('span', `${text.window} ${window} · ${text.tab} ${index + 1}`)
    position.style.cssText = 'font-size:.875em; white-space:nowrap; color:GrayText'
    const address = element('bdi', url)
    address.title = url
    address.style.cssText = 'overflow:hidden; text-overflow:ellipsis; white-space:nowrap'
    label.append(box, position, address)
    list.append(label)
    return { label, box, token, key: url.toLowerCase() }
  })

  let visible = items
  function update(notify) {
    const tokens = items.filter(item => item.box.checked).map(item => item.token)
    count.textContent = `${text.selected}: ${tokens.length} / ${items.length} · ${text.visible}: ${visible.length}`
    clear.disabled = !tokens.length
    select.disabled = visible.every(item => item.box.checked)
    if (notify) onSelection(tokens)
  }

  function filter() {
    const query = search.value.trim().toLowerCase()
    visible = items.filter(({ label, key }) => {
      const match = key.includes(query)
      label.style.display = match ? 'flex' : 'none'
      return match
    })
    list.hidden = !visible.length
    empty.hidden = !!visible.length
    update(false)
  }

  const events = new AbortController()
  const options = { signal: events.signal }
  search.addEventListener('input', filter, options)
  search.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault()
      visible[0]?.box.focus()
    }
  }, options)
  list.addEventListener('change', () => update(true), options)
  select.addEventListener('click', () => {
    for (const { box } of visible) box.checked = true
    update(true)
  }, options)
  clear.addEventListener('click', () => {
    for (const { box } of items) box.checked = false
    update(true)
  }, options)

  root.append(toolbar, count, empty, list)
  filter()
  container.append(root)
  return () => {
    events.abort()
    root.remove()
  }
}
