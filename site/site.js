const root = document.documentElement;
const byId = id => document.getElementById(id);
const theme = byId('theme');
const gallery = byId('gallery');
const spaces = [...document.querySelectorAll('.space')];
const language = byId('language');
const windows = document.querySelector('.windows');
const step = byId('step');
const copy = byId('copy');
const labels = [...document.querySelectorAll('[data-pl]')];
const aria = [...document.querySelectorAll('[data-label-pl]')];
for (const el of labels) el.dataset.en = el.textContent;
for (const el of aria) el.dataset.labelEn = el.ariaLabel;

function preference(key, value) {
  try {
    if (value === undefined) return localStorage.getItem('omaspaces.' + key);
    localStorage.setItem('omaspaces.' + key, value);
  } catch {
    // Embedded previews and private windows can block storage.
  }
}

function applyTheme() {
  root.dataset.theme = theme.value;
  document.querySelector('.theme-name').textContent = theme.selectedOptions[0].textContent;
  drawLookout(document.querySelector('canvas'), theme.value);
}
const saved = preference('theme');
if ([...theme.options].some(option => option.value === saved)) theme.value = saved;
theme.onchange = () => {
  applyTheme();
  preference('theme', theme.value);
};
applyTheme();

const demo = {
  code: {
    en: ['Review the focus fix', 'The agent is checking a change in a background window. Open the Space to inspect the diff.', 'Check the highlighted lines. The agent will wait until you hand control back.'],
    pl: ['Sprawdź poprawkę', 'Agent sprawdza zmianę w tle. Przejmij okno, żeby zobaczyć różnice w kodzie.', 'Przejrzyj wyróżnione linie. Agent poczeka, aż oddasz mu okno.']
  },
  train: {
    en: ['Review the train booking', 'The agent paused for you to check the route. Try taking over this Space.', 'You have control. Check the Kyoto to Tokyo route, then let the agent continue.'],
    pl: ['Sprawdź rezerwację', 'Agent czeka na sprawdzenie trasy. Przejmij to okno.', 'Teraz Ty sterujesz. Sprawdź trasę z Kioto do Tokio i oddaj okno agentowi.']
  },
  report: {
    en: ['Read the weekly report', 'The agent finished and left the report open for you.', 'The report stays in your hands until you close it or an agent explicitly reclaims it.'],
    pl: ['Przeczytaj raport tygodniowy', 'Agent zakończył zadanie i zostawił Ci otwarty raport.', 'Raport zostaje u Ciebie do zamknięcia okna albo ponownego przejęcia przez agenta.']
  }
};
let selected = spaces[1];
const phase = {code: 0, train: 0, report: 0};
const tr = (en, pl) => root.lang === 'pl' ? pl : en;

function renderDemo() {
  const id = selected.dataset.id;
  const state = phase[id];
  const report = id === 'report';
  if (state === 1) windows.dataset.held = id;
  else delete windows.dataset.held;
  const [title, opening, held] = demo[id][root.lang];
  for (const space of spaces) {
    const key = space.dataset.id;
    const badge = space.querySelector('.status');
    const stage = phase[key];
    space.setAttribute('aria-pressed', space === selected);
    badge.textContent = stage === 0 ? badge.dataset[root.lang] : stage === 1 ?
      tr('In your hands','U Ciebie') : tr('Agent working','Agent pracuje');
    badge.classList.toggle('waiting', key === 'train' && !stage);
  }
  byId('task').textContent = state === 2 ? tr('Back with the agent','Okno wróciło do agenta') : title;
  byId('detail').textContent = [opening, held, tr('The agent resumed in the same tab. Your desktop stays in focus.', 'Agent kontynuuje na tej samej karcie. Możesz wrócić do pracy.')][state];
  step.querySelector('span').textContent = state === 0 ?
    (report ? tr('Show report','Pokaż raport') : tr('Take over','Przejmij')) :
    state === 1 && !report ? tr('Hand back','Oddaj agentowi') : tr('Reset demo','Powtórz demo');
}
spaces.forEach(space => {
  space.onclick = () => { selected = space; renderDemo(); };
});
step.onclick = () => {
  const id = selected.dataset.id;
  phase[id] = (phase[id] + 1) % (id === 'report' ? 2 : 3);
  renderDemo();
};
function setLanguage(lang) {
  root.lang = lang;
  for (const el of labels) el.textContent = el.dataset[lang];
  for (const el of aria) el.ariaLabel = tr(el.dataset.labelEn, el.dataset.labelPl);
  language.querySelector('span').textContent = tr('PL','EN');
  language.ariaLabel = tr('Zmień język na polski','Switch to English');
  document.title = tr('OmaSpaces — Chrome workspaces for AI agents on Omarchy', 'OmaSpaces — Okna Chrome dla agentów AI na Omarchy') + ' · 8b49.cc';
  renderDemo();
}
setLanguage((preference('lang') || navigator.language).startsWith('pl') ? 'pl' : 'en');
language.onclick = () => {
  setLanguage(tr('pl','en'));
  preference('lang', root.lang);
};

byId('screens').onclick = () => gallery.showModal();
gallery.onclick = e => {
  if (e.target !== gallery) return;
  const box = gallery.getBoundingClientRect();
  if (e.clientX < box.left || e.clientX > box.right || e.clientY < box.top || e.clientY > box.bottom) gallery.close();
};
const tabs = [...gallery.querySelectorAll('.tabs button')];
tabs.forEach((tab, index) => {
  tab.onclick = () => {
    tabs.forEach(b => b.setAttribute('aria-pressed', b === tab));
    gallery.querySelectorAll('img').forEach((img, i) => { img.hidden = i !== index; });
  };
});

let reset;
copy.onclick = async () => {
  const commands = byId('commands');
  const label = copy.querySelector('span');
  try {
    await navigator.clipboard.writeText(commands.textContent);
    label.textContent = tr('Copied','Skopiowano');
  } catch {
    window.getSelection().selectAllChildren(commands);
    label.textContent = tr('Press Ctrl+C','Naciśnij Ctrl+C');
  }
  clearTimeout(reset);
  reset = setTimeout(() => { label.textContent = label.dataset[root.lang]; }, 2500);
};
