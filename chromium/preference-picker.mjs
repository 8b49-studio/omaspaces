// Mount in the extension's options page. Undo receipts live only in this picker.
export function mountPreferencePicker(root, adapter) {
  const doc = root.ownerDocument
  const lang = root.closest('[lang]')?.lang || doc.documentElement.lang || navigator.language
  const text = /^pl(-|$)/i.test(lang) ? {
    title: 'Ustawienia rozszerzenia', export: 'Eksportuj JSON', import: 'Importuj JSON',
    new: 'nowe', same: 'bez zmian', conflict: 'konflikt',
    overwrite: 'Nadpisz istniejące ustawienia przy konflikcie',
    apply: 'Zastosuj wybrane', undo: 'Cofnij ostatni import',
    ready: 'Sprawdź wybór. Domyślnie zachowasz obecne ustawienia.',
    empty: 'Brak pasujących ustawień.', unchanged: 'Brak zmian.',
    applied: 'Zastosowano zmiany. Możesz je cofnąć do zamknięcia strony.',
    undone: 'Cofnięto import.', exported: 'Rozpoczęto pobieranie.',
    invalid: 'Nie można odczytać ustawień. Sprawdź plik i wersję rozszerzenia.',
    failed: 'Operacja nie powiodła się. Sprawdź bieżące ustawienia.',
  } : {
    title: 'Extension preferences', export: 'Export JSON', import: 'Import JSON',
    new: 'new', same: 'unchanged', conflict: 'conflict',
    overwrite: 'Overwrite existing preferences on conflict',
    apply: 'Apply selected', undo: 'Undo last import',
    ready: 'Review your selection. Existing preferences are kept by default.',
    empty: 'No matching preferences.', unchanged: 'No changes.',
    applied: 'Changes applied. You can undo them until you close this page.',
    undone: 'Import undone.', exported: 'Download started.',
    invalid: 'Cannot read preferences. Check the file and extension version.',
    failed: 'Operation failed. Check your current preferences.',
  }

  function element(tag, name, label = '') {
    const node = doc.createElement(tag)
    if (name) node.dataset.pref = name
    if (tag === 'button') node.type = 'button'
    node.textContent = label
    return node
  }

  const panel = element('fieldset')
  panel.style.cssText = 'min-width:0; overflow-wrap:anywhere; display:grid; gap:.6em'
  const download = element('button', 'export', text.export)
  const upload = element('button', 'import', text.import)
  const file = element('input', 'file')
  file.type = 'file'
  file.accept = '.json,application/json'
  file.hidden = true
  const preview = element('div', 'preview')
  const policy = element('label')
  const overwrite = element('input', 'overwrite')
  overwrite.type = 'checkbox'
  policy.append(overwrite, ' ', text.overwrite)
  const apply = element('button', 'apply', text.apply)
  const undo = element('button', 'undo', text.undo)
  const status = element('output', 'status')
  const toolbar = element('div')
  const actions = element('div')
  toolbar.append(download, ' ', upload, file)
  actions.append(apply, ' ', undo)
  panel.append(element('legend', null, text.title), toolbar, preview, policy, actions, status)
  root.append(panel)

  const receipts = []
  let header
  let choices = []

  function update() {
    apply.disabled = !choices.some(({ box, status }) =>
      box.checked && (status === 'new' || (status === 'conflict' && overwrite.checked)))
    undo.disabled = !receipts.length
  }

  function clear() {
    header = null
    choices = []
    preview.replaceChildren()
    overwrite.checked = false
    policy.hidden = true
    update()
  }

  async function run(action, failure = text.failed) {
    if (!panel.parentNode || panel.disabled) return
    panel.disabled = true
    status.textContent = ''
    try {
      status.textContent = await action()
    } catch {
      status.textContent = failure
    } finally {
      panel.disabled = false
      update()
    }
  }

  download.addEventListener('click', () => run(async () => {
    const json = JSON.stringify(await adapter.snapshot(), null, 2)
    const link = element('a')
    link.download = 'preferences.json'
    link.href = URL.createObjectURL(new Blob([json], { type: 'application/json' }))
    link.click()
    setTimeout(() => URL.revokeObjectURL(link.href), 0)
    return text.exported
  }))

  upload.addEventListener('click', () => file.click())
  file.addEventListener('change', () => run(async () => {
    clear()
    const selected = file.files[0]
    file.value = ''
    if (!selected) return ''
    const packet = JSON.parse(await selected.text())
    const rows = await adapter.preview(packet)
    header = { extensionId: packet.extensionId, schemaVersion: packet.schemaVersion }
    choices = rows.map(({ key, status, incoming }) => {
      const label = element('label')
      label.style.display = 'block'
      const box = element('input')
      box.type = 'checkbox'
      box.dataset.prefKey = key
      box.checked = status !== 'same'
      box.disabled = status === 'same'
      label.append(box, ' ', element('bdi', null, key), ' · ', text[status])
      preview.append(label)
      return { key, status, incoming, box }
    })
    policy.hidden = !rows.some(row => row.status === 'conflict')
    return rows.length ? text.ready : text.empty
  }, text.invalid))

  panel.addEventListener('change', update)
  apply.addEventListener('click', () => run(async () => {
    const selected = choices.filter(({ box }) => box.checked)
    const values = Object.fromEntries(selected.map(({ key, incoming }) => [key, incoming]))
    const receipt = await adapter.apply({ ...header, values }, overwrite.checked ? 'replace' : 'keep')
    clear()
    if (!receipt.changes.length) return text.unchanged
    receipts.push(receipt)
    return text.applied
  }))

  undo.addEventListener('click', () => run(async () => {
    await adapter.rollback(receipts.at(-1))
    receipts.pop()
    clear()
    return text.undone
  }))
  clear()
  return () => {
    panel.remove()
    receipts.length = 0
    clear()
  }
}
