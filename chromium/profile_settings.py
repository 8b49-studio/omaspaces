"""Extend Chromium's existing Settings page and profile statistics callback."""
from pathlib import Path


def insert(path, anchor, code, name, comment="//"):
    start, end = [f"{comment} {kind} OmaSpaces {name}" for kind in ("Begin", "End")]
    if comment == "<!--":
        start += " -->"
        end += " -->"
    source = path.read_text()
    if start in source:
        before, tail = source.split(start)
        _, after = tail.split(end + "\n")
        source = before + after
    if source.count(anchor) != 1:
        raise ValueError(f"Unexpected {name} insertion point in {path}")
    patched = source.replace(anchor, f"{start}\n{code.rstrip()}\n{end}\n{anchor}")
    if path.read_text() != patched:
        path.write_text(patched)


def apply_settings(chrome):
    ui = chrome / "browser/ui/webui/settings"
    people = chrome / "browser/resources/settings/people_page"
    ts = people / "people_page.ts"
    insert(ui / "settings_ui.cc",
           "  AddSettingsPageUIHandler(std::make_unique<AppearanceHandler>(web_ui));",
           '  html_source->AddString("omaProfilePath", profile->GetPath().AsUTF8Unsafe());',
           "path")
    insert(ui / "profile_info_handler.cc",
           "  FireWebUIListener(kProfileStatsCountReadyEventName, base::Value(count));",
           """  base::DictValue categories;
  for (const auto& stat : stats) {
    categories.Set(stat.category, stat.count);
  }
  FireWebUIListener("oma-profile-counts", categories);""", "counts")
    insert(ts, "      profileName_: {type: String},",
           "      omaCounts_: {type: String},", "state")
    insert(ts, "    let useProfileNameAndIcon = true;", """    this.addWebUiListener('oma-profile-counts', (counts: Record<string, number>) => {
      this.omaCounts_ = [
        ['Bookmarks', 'Bookmarks'], ['History', 'BrowsingHistory'],
        ['Passwords', 'Passwords'], ['Autofill', 'Autofill'],
      ].map(([label, key]) => `${label} ${counts[key!] ?? '…'}`).join(' · ');
    });""", "listener")
    insert(ts, "  protected onImportDataClick_() {",
           Path(__file__).with_name("profile.ts.inc").read_text(), "methods")
    insert(people / "people_page.html.ts",
           '    <cr-link-row id="importDataDialogTrigger" label="$i18n{importTitle}"',
           Path(__file__).with_name("profile.html.inc").read_text(), "actions", "<!--")

    bookmarks = chrome / "browser/resources/bookmarks"
    insert(bookmarks / "toolbar.ts",
           "  protected onMenuButtonOpenClick_(e: Event) {",
           """  protected canOmaImport_(): boolean {
    return this.globalCanEdit_;
  }

  protected transferOmaBookmarks_(isImport: boolean): void {
    const manager = BookmarksCommandManagerElement.getInstance();
    const command = isImport ? Command.IMPORT : Command.EXPORT;
    if (manager.canExecute(command, this.selectedItems_)) {
      manager.handle(command, this.selectedItems_);
    }
  }""", "transfer")
    insert(bookmarks / "toolbar.html.ts",
           '  <cr-icon-button iron-icon="cr:more-vert" id="menuButton"',
           """  ${this.narrow_ ? '' : html`
    <cr-button id="oma-import-html" ?disabled="${!this.canOmaImport_()}"
        @click="${() => this.transferOmaBookmarks_(true)}">
      $i18n{menuImport}
    </cr-button>
    <cr-button id="oma-export-html"
        @click="${() => this.transferOmaBookmarks_(false)}">
      $i18n{menuExport}
    </cr-button>
  `}""", "transfer", "<!--")
