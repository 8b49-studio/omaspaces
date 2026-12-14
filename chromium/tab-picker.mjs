// Start empty. Report changes in inspect-tabs order, including filtered-out selections.
export function mountTabPicker(container, rows, onSelection) {
  const doc = container.ownerDocument
  const lang = container.closest('[lang]')?.lang ?? doc.documentElement.lang
  const text = /^pl(-|$)/i.test(lang) ? {
    search: 'Szukaj w adresach kart', select: 'Zaznacz widoczne', clear: 'Odznacz wszystko',
    selected: 'Zaznaczone', visible: 'Widoczne', window: 'Okno', tab: 'Karta',
    previous: 'Poprzednia strona', next: 'Następna strona', page: 'Strona',
    empty: 'Brak kart', noMatch: 'Brak pasujących kart',
  } : {
    search: 'Search tab URLs', select: 'Select visible', clear: 'Clear all',
    selected: 'Selected', visible: 'Visible', window: 'Window', tab: 'Tab',
    previous: 'Previous page', next: 'Next page', page: 'Page',
    empty: 'No tabs', noMatch: 'No matching tabs',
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
  const select = element('button', text.select)
  const clear = element('button', text.clear)
  const pager = element('div')
  pager.style.cssText = 'flex-wrap:wrap; align-items:center; gap:.5em'
  const previous = element('button', text.previous)
  const next = element('button', text.next)
  const pageNumber = element('span')
  pageNumber.setAttribute('aria-live', 'polite')
  pager.append(previous, pageNumber, next)
  for (const button of [select, clear, previous, next]) {
    button.type = 'button'
    button.style.font = 'inherit'
  }
  toolbar.append(search, select, clear)
  const count = element('output')
  const list = element('div')
  list.style.cssText = 'overflow:auto; max-height:min(45vh, 30em); border:1px solid var(--edge,GrayText); border-radius:.65rem'
  const empty = element('div', rows.length ? text.noMatch : text.empty)
  const pageSize = 50
  const items = rows.map(row => ({ row, key: row.url.toLowerCase(), checked: false }))
  let visible = items
  let start = 0

  function renderRow(item, offset) {
    const { window, index, url } = item.row
    const label = element('label')
    label.style.cssText = 'display:flex; padding:.4em; align-items:center; gap:.6em; cursor:pointer'
    const box = element('input')
    box.type = 'checkbox'
    box.value = start + offset
    box.checked = item.checked
    const position = element('span', `${text.window} ${window} · ${text.tab} ${index + 1}`)
    position.style.cssText = 'font-size:.875em; white-space:nowrap; color:var(--fg,GrayText)'
    const address = element('bdi', url)
    address.title = url
    address.style.cssText = 'overflow:hidden; text-overflow:ellipsis; white-space:nowrap'
    label.append(box, position, address)
    return label
  }

  function update(notify) {
    const selected = items.filter(item => item.checked)
    count.textContent = `${text.selected}: ${selected.length} / ${items.length} · ${text.visible}: ${visible.length}`
    clear.disabled = !selected.length
    select.disabled = visible.every(item => item.checked)
    if (notify) onSelection(selected.map(item => item.row.token))
  }

  function showPage(offset, focus = false) {
    start = offset
    list.replaceChildren(...visible.slice(start, start + pageSize).map(renderRow))
    list.scrollTop = 0
    list.hidden = !visible.length
    empty.hidden = !!visible.length
    pager.style.display = visible.length > pageSize ? 'flex' : 'none'
    previous.disabled = start === 0
    next.disabled = start + pageSize >= visible.length
    pageNumber.textContent = `${text.page} ${start / pageSize + 1} / ${Math.ceil(visible.length / pageSize)}`
    if (focus) list.querySelector('input')?.focus()
  }

  function filter() {
    const query = search.value.trim().toLowerCase()
    visible = query ? items.filter(item => item.key.includes(query)) : items
    showPage(0)
    update(false)
  }

  const events = new AbortController()
  const options = { signal: events.signal }
  search.addEventListener('input', filter, options)
  search.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault()
      showPage(0, true)
    }
  }, options)
  list.addEventListener('change', event => {
    visible[event.target.value].checked = event.target.checked
    update(true)
  }, options)
  previous.addEventListener('click', () => showPage(start - pageSize, true), options)
  next.addEventListener('click', () => showPage(start + pageSize, true), options)
  function setChecked(targets, checked) {
    for (const item of targets) item.checked = checked
    for (const box of list.querySelectorAll('input')) box.checked = checked
    update(true)
  }
  select.addEventListener('click', () => setChecked(visible, true), options)
  clear.addEventListener('click', () => setChecked(items, false), options)

  root.append(toolbar, count, pager, empty, list)
  filter()
  container.append(root)
  return () => {
    events.abort()
    root.remove()
  }
}
