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

const tr = (en, pl) => root.lang === 'pl' ? pl : en;
const take = { label: ['Take control', 'Przejmij'], icon: 'pointer', next: 'held' };
const states = {
  waiting: { title: ['Agent waiting', 'Agent czeka'], action: take },
  working: { title: ['Agent working', 'Agent pracuje'], action: take },
  held: {
    title: ['You have control', 'Ty sterujesz'],
    action: { label: ['Hand to agent', 'Oddaj agentowi'], icon: 'return', next: 'working' }
  },
  kept: {
    title: ['Saved for you', 'Zachowane'],
    action: { label: ['Show report', 'Pokaż raport'], icon: 'arrow', next: 'reading' }
  },
  reading: {
    title: ['Your report', 'Twój raport'],
    action: { label: ['Overview', 'Przegląd'], icon: 'grid', next: 'kept' }
  }
};
const details = {
  code: {
    working: ['The agent is reviewing the change to window focus.', 'Agent sprawdza zmianę w kodzie okna.'],
    held: ['Review the highlighted lines. The agent will wait.', 'Sprawdź wyróżnione linie kodu. Agent poczeka.']
  },
  train: {
    waiting: ['Take control to check the train from Kyoto to Tokyo.', 'Przejmij kartę, żeby sprawdzić połączenie z Kioto do Tokio.'],
    held: ['Check the 10:32 departure, then hand the tab back.', 'Sprawdź godzinę odjazdu i oddaj kartę agentowi.'],
    working: ['The agent resumed the trip search in the same tab.', 'Agent znów szuka połączeń w tej samej karcie.']
  },
  report: {
    kept: ['The agent finished and left the weekly report open.', 'Agent zakończył pracę i zostawił otwarty raport tygodniowy.'],
    reading: ['The report stays open when you switch windows.', 'Raport pozostanie otwarty, gdy zmienisz okno.']
  }
};
const desk = document.querySelector('.desk');
let selected = document.querySelector('.space[aria-pressed=true]');

function renderDemo() {
  const { id, state } = selected.dataset;
  const { title, action } = states[state];
  const expanded = state === 'held' || state === 'reading';
  desk.dataset.state = state;
  if (expanded) windows.dataset.held = id;
  else delete windows.dataset.held;
  for (const space of spaces) {
    space.setAttribute('aria-pressed', space === selected);
    space.querySelector('.status').textContent = tr(...states[space.dataset.state].title);
  }
  byId('task').textContent = tr(...title);
  byId('detail').textContent = tr(...details[id][state]);
  desk.querySelector('.owner use').setAttribute('href', expanded || state === 'kept' ? '#person' : '#agent');
  step.querySelector('span').textContent = tr(...action.label);
  step.querySelector('use').setAttribute('href', '#' + action.icon);
}
spaces.forEach(space => {
  space.onclick = () => { selected = space; renderDemo(); };
});
step.onclick = () => {
  selected.dataset.state = states[selected.dataset.state].action.next;
  renderDemo();
  if (selected.getBoundingClientRect().bottom > innerHeight) {
    byId('demo').scrollIntoView();
  }
};

function setLanguage(lang) {
  root.lang = lang;
  for (const el of labels) el.textContent = el.dataset[lang];
  for (const el of aria) el.ariaLabel = tr(el.dataset.labelEn, el.dataset.labelPl);
  language.querySelector('span').textContent = tr('PL','EN');
  language.ariaLabel = tr('Zmień język na polski','Switch to English');
  document.title = tr('OmaSpaces · Chrome workspaces for AI agents on Omarchy', 'OmaSpaces · Okna Chrome dla agentów AI na Omarchy') + ' · 8B49 Studio';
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
