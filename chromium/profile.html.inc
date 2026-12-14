    <div class="cr-row">
      <div class="flex cr-padded-text">
        <div>OmaSpaces · ${this.profileName_}</div>
        <div class="secondary oma-path">${this.omaPath_}</div>
      </div>
      <cr-button @click="${this.copyOmaPath_}">Copy path</cr-button>
    </div>
    <cr-link-row id="oma-counts" label="Profile data"
        .subLabel="${this.omaCounts_}"
        @click="${this.refreshOmaCounts_}">
    </cr-link-row>
    <cr-link-row id="oma-export" label="Import or export bookmarks"
        sub-label="Transfer HTML files in the bookmark manager"
        @click="${this.openOmaBookmarks_}" external>
    </cr-link-row>
    <cr-link-row id="oma-addons" label="Extensions"
        sub-label="Manage installed extensions or load an unpacked build in developer mode"
        @click="${this.openOmaExtensions_}" external>
    </cr-link-row>
