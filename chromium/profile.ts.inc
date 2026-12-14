  protected readonly omaPath_: string = loadTimeData.getString('omaProfilePath');
  protected accessor omaCounts_: string = 'Show counts for this profile';

  protected async copyOmaPath_(): Promise<void> {
    await navigator.clipboard.writeText(this.omaPath_);
  }

  protected refreshOmaCounts_(): void {
    this.omaCounts_ = 'Counting…';
    ProfileInfoBrowserProxyImpl.getInstance().getProfileStatsCount();
  }

  protected openOmaBookmarks_(): void {
    OpenWindowProxyImpl.getInstance().openUrl('chrome://bookmarks/');
  }

  protected openOmaExtensions_(): void {
    OpenWindowProxyImpl.getInstance().openUrl('chrome://extensions/');
  }

  protected async importOmaExtensions_(event: Event): Promise<void> {
    const row = event.currentTarget as HTMLElementTagNameMap['cr-link-row'];
    if (row.disabled) {
      return;
    }
    row.disabled = true;
    row.subLabel = 'Opening the source profile chooser…';
    let launched: boolean;
    try {
      launched = await sendWithPromise<boolean>('omaImportExtensions');
    } catch {
      launched = false;
    }
    row.subLabel = launched ?
        'Choose a source profile in the import window.' :
        'The import launcher is unavailable. Try again.';
    row.disabled = false;
  }
