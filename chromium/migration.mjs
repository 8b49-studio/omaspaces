const say = (en, polish) => pl ? polish : en
document.body.classList.add('transfer')
const summary = document.createElement('section')
summary.id = 'summary'
document.querySelector('h1').after(summary)
const line = (parent, tag, value) => {
  const node = document.createElement(tag)
  node.textContent = value
  parent.append(node)
  return node
}
line(summary, 'strong', plan.from + ' → ' + plan.to)
const section = document.createElement('section')
section.id = 'extensions'
save.after(section)
const addons = document.createElement('div')
addons.id = 'addons'

if (plan.restore === 'store' || plan.restore === 'prompt') {
  const title = say('Choose extensions to reinstall', 'Wybierz rozszerzenia do ponownej instalacji')
  document.title = 'OmaSpaces · ' + title
  document.querySelector('h1').textContent = title
  document.querySelector('#picker').remove()
  save.remove()
  document.querySelector('p').textContent = plan.restore === 'store'
    ? say('Open the selected Chrome Web Store pages in the destination profile and install each extension manually.',
      'Otwórz wybrane strony Chrome Web Store w profilu docelowym i zainstaluj każde rozszerzenie ręcznie.')
    : say('Review each installation prompt in the destination profile. You can accept or decline each one.',
      'Sprawdź prośby o instalację w profilu docelowym. Każdą możesz zaakceptować lub odrzucić.')
  section.append(addons)
  window.omaSelection = new Promise(resolve => {
    const actions = line(section, 'div', '')
    actions.style.cssText = 'display:flex; flex-wrap:wrap; gap:.6rem'
    const submit = line(actions, 'button', '')
    submit.id = 'restore-selected'
    submit.style.cssText = 'background:var(--accent); color:var(--bg); font-weight:600; border:none'
    const cancel = line(actions, 'button', say('Cancel', 'Anuluj'))
    cancel.id = 'cancel-restore'
    const label = plan.restore === 'store'
      ? say('Open Chrome Web Store pages', 'Otwórz strony Chrome Web Store')
      : say('Review installation prompts', 'Sprawdź prośby o instalację')
    const finish = ids => {
      section.inert = true
      submit.disabled = cancel.disabled = true
      resolve(ids)
    }
    const update = ids => {
      submit.textContent = label + ' (' + ids.length + ')'
      submit.disabled = !ids.length
      submit.style.opacity = ids.length ? '1' : '.5'
      submit.onclick = () => finish(ids)
    }
    cancel.onclick = () => finish([])
    update([])
    mountExtensionPicker(addons, plan.extensions, update)
  })
} else {
  document.title = 'OmaSpaces · ' + say('Profile transfer', 'Przenoszenie profilu')
  document.querySelector('h1').textContent = say('Review your transfer', 'Sprawdź dane do przeniesienia')
  const stats = document.createElement('div')
  summary.append(stats)
  for (const [label, value] of [
    [say('Local bookmarks', 'Zakładki lokalne'), plan.bookmarks],
    [say('Account bookmarks', 'Zakładki konta'), plan.accountBookmarks],
    [say('History URLs', 'Adresy w historii'), plan.history],
    [say('Tabs', 'Karty'), rows.length],
    [say('Extensions', 'Rozszerzenia'), plan.extensions.length],
  ]) {
    const cell = line(stats, 'div', label)
    line(cell, 'b', value ?? '—')
  }
  line(summary, 'small', say('Bookmark and history counts are for reference only. No site logins are transferred.',
    'Zakładki i historia są tu tylko zliczane. Logowania do stron nie są przenoszone.'))
  if (rows.length) line(summary, 'h2', say('Tabs', 'Karty'))
  const status = plan.session.status
  const reason = {
    missing: say('No saved session.', 'Brak zapisanej sesji.'),
    encrypted: say('Encrypted session.', 'Sesja zaszyfrowana.'),
    unsupported: say('Unsupported session.', 'Nieobsługiwany format sesji.'),
    invalid: say('Cannot read the session.', 'Nie można odczytać sesji.'),
    export: say('Using a text export.', 'Wczytano adresy z pliku tekstowego.'),
    supported: say('Saved session.', 'Zapisana sesja.'),
  }[status]
  const version = plan.session.version
  const message = line(summary, 'div', (version == null ? '' : 'SNSS v' + version + ' · ') + reason)
  message.id = 'session'
  if (!rows.length) {
    document.querySelector('#picker').hidden = save.hidden = true
    document.querySelector('p').textContent = say(
      'To choose tabs, supply a text export with --urls FILE.',
      'Aby wybrać karty, wskaż plik z adresami przez --urls PLIK.')
  }
  line(section, 'h2', say('Extensions to reinstall', 'Rozszerzenia do ponownej instalacji'))
  line(section, 'small', say('Select names to save a list or see store links. Install manually.',
    'Zaznacz nazwy, by zapisać listę lub zobaczyć linki do sklepu. Instalacja jest ręczna.'))
  section.append(addons)
  const review = line(section, 'div', '')
  review.id = 'review'
  const names = new Map(plan.extensions.map(row => [row.id, row.name]))
  mountExtensionPicker(addons, plan.extensions, ids => {
    review.replaceChildren()
    if (!ids.length) return
    const actions = line(review, 'div', '')
    actions.style.cssText = 'grid-column:1/-1; display:flex; align-items:center; flex-wrap:wrap; gap:.6rem'
    line(actions, 'h3', 'Chrome Web Store')
    const download = line(actions, 'button', say('Save list (JSON)', 'Zapisz listę (JSON)'))
    download.style.padding = '.2rem .55rem'
    download.onclick = () => {
      const link = document.createElement('a')
      link.download = 'omaspaces-extensions.json'
      const json = JSON.stringify({version:1, extensions:ids})
      link.href = URL.createObjectURL(new Blob([json], {type:'application/json'}))
      link.click()
      setTimeout(() => URL.revokeObjectURL(link.href), 1000)
    }
    for (const id of ids) {
      const link = line(review, 'a', names.get(id))
      link.href = 'https://chromewebstore.google.com/detail/' + id
      link.target = '_blank'
    }
  })
}
