// Optional sections in the offline preview. Only explicit store links leave the page.
const say = (en, polish) => pl ? polish : en
document.body.classList.add('transfer')
document.title = 'OmaSpaces · ' + say('Profile transfer', 'Przenoszenie profilu')
document.querySelector('h1').textContent = say('Review your transfer', 'Sprawdź dane do przeniesienia')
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
const section = document.createElement('section')
section.id = 'extensions'
save.after(section)
line(section, 'h2', say('Extensions to reinstall', 'Rozszerzenia do ponownej instalacji'))
line(section, 'small', say('Select names to save a list or see store links. Install manually.',
  'Zaznacz nazwy, by zapisać listę lub zobaczyć linki do sklepu. Instalacja jest ręczna.'))
const addons = line(section, 'div', '')
addons.id = 'addons'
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
