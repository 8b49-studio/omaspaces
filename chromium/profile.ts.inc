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
