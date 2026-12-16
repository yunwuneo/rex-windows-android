import type { BoardWidgetStyle, PlayerShortcutAction } from "@/types/phase4";

export interface Phase4Dictionary {
  sidebar: {
    goOpen: string;
    goOpenShortcut: string;
    reorderBanner: string;
    resetDefault: string;
    doneReorder: string;
    ctxOpen: string;
    ctxHide: string;
    ctxMoveUp: string;
    ctxMoveDown: string;
    ctxReorder: string;
    ctxSettings: string;
    hiddenBadge: string;
    updateAvailable: string;
    visAuto: string;
    visShow: string;
    visHide: string;
    homeCannotHide: string;
    dragAnnouncements: {
      grabbed: string;
      movedUp: string;
      movedDown: string;
      committed: string;
      cancelled: string;
    };
  };
  environment: {
    sectionTitle: string;
    boardsSectionTitle: string;
    newEnv: string;
    editEnv: string;
    deleteEnv: string;
    deleteConfirmTitle: string;
    deleteConfirmDesc: string;
    cannotDeleteLast: string;
    nameLabel: string;
    namePlaceholder: string;
    nameRequired: string;
    defaultBoardLabel: string;
    avatarTabPreset: string;
    avatarTabCustom: string;
    customGlyphLabel: string;
    customGlyphPlaceholder: string;
    pickCustomAvatar: string;
    clearCustomAvatar: string;
    customAvatarHint: string;
    avatarCategories: {
      cinema: string;
      atmosphere: string;
      badge: string;
      stamp: string;
    };
    editCurrentHome: string;
    manageConfigs: string;
    importConfig: string;
    switchedToast: string;
    createdToast: string;
    updatedToast: string;
    deletedToast: string;
  };
  commandPalette: {
    placeholder: string;
    escHint: string;
    empty: string;
    groupPages: string;
    groupBoards: string;
    groupEnvironments: string;
    groupActions: string;
    hiddenTag: string;
    actionQuickPlay: string;
    actionEditHome: string;
    actionManageBoards: string;
    actionImportBoard: string;
    actionOpenSettings: string;
    actionToggleTheme: string;
    actionToggleLocale: string;
    quickPlayTitle: string;
    quickPlaySubtitle: string;
    quickPlayPlaceholder: string;
    quickPlaySubmit: string;
  };
  board: {
    styles: Record<BoardWidgetStyle, { label: string; desc: string }>;
    variants: {
      single: string;
      carousel: string;
      grid2x1: string;
      grid2x2: string;
      grid3x2: string;
      grid4x4: string;
      grid4x2: string;
      portrait: string;
      wide: string;
      grid3x3: string;
      col1: string;
      col2: string;
      standard: string;
      large: string;
    };
    editor: {
      editingTitle: string;
      unsavedDot: string;
      addSection: string;
      resetOriginal: string;
      discardTitle: string;
      discardDesc: string;
      discardConfirm: string;
      saveChanges: string;
      savedToast: string;
      undo: string;
      redo: string;
      editHome: string;
      manageConfigs: string;
      lockedBadge: string;
      lockedHint: string;
      unlockTemp: string;
      gotoInterfaceUnlock: string;
      subscribedBadge: string;
      detachBtn: string;
      detachTitle: string;
      detachDesc: string;
      detachConfirm: string;
      sectionTitlePlaceholder: string;
      stylePickerTitle: string;
      variantLabel: string;
      configSource: string;
      duplicateSection: string;
      copyToOtherBoard: string;
      copiedToBoard: string;
      deleteSection: string;
      hiddenSectionRow: string;
      sourceDrivemby: string;
      sourceRexscript: string;
      sourceSavedFilter: string;
      sourceSubscriptions: string;
      missingModuleTitle: string;
      missingModuleDesc: string;
      gotoModules: string;
      enableModule: string;
      removeSection: string;
      cachedBadge: string;
      emptySection: string;
      viewDetails: string;
      itemsCount: string;
    };
    addDialog: {
      title: string;
      tabDrivemby: string;
      tabRexscript: string;
      tabSavedFilters: string;
      presets: {
        resume: string;
        nextUp: string;
        latest: string;
        movies: string;
        tvshows: string;
        boxsets: string;
        watchlist: string;
        favorites: string;
      };
      sectionTitleLabel: string;
      styleLabel: string;
      noModules: string;
      noSavedFilters: string;
      addButton: string;
    };
    manageDialog: {
      title: string;
      newBlank: string;
      newDefault: string;
      rename: string;
      duplicate: string;
      lock: string;
      unlock: string;
      exportJson: string;
      exportedToast: string;
      delete: string;
      cannotDeleteLast: string;
      syncNow: string;
      syncedToast: string;
      sectionsCount: string;
    };
    importDialog: {
      title: string;
      tabJson: string;
      tabUrl: string;
      jsonPlaceholder: string;
      selectFile: string;
      urlLabel: string;
      urlPlaceholder: string;
      nameLabel: string;
      namePlaceholder: string;
      missingModulesWarning: string;
      importAnyway: string;
      importButton: string;
      subscribeButton: string;
      importSuccess: string;
    };
  };
  discover: {
    title: string;
    moduleBrowser: string;
    manageModules: string;
    tabs: {
      featured: string;
      movies: string;
      tv: string;
      anime: string;
      trending: string;
      ai: string;
    };
    officialModules: string;
    addToHome: string;
    addedToHome: string;
    tmdbKeyBanner: string;
    configureKey: string;
    noModulesTitle: string;
    noModulesDesc: string;
    browser: {
      title: string;
      searchPlaceholder: string;
      sourceAll: string;
      sourceBundled: string;
      sourceRemote: string;
      sourceLocal: string;
      importModule: string;
      capAll: string;
      capList: string;
      capSearch: string;
      capDetail: string;
      capStream: string;
      capSubtitle: string;
      capDanmu: string;
      capAiSearch: string;
      statusEnabled: string;
      statusDisabled: string;
      statusUpdatable: string;
      entryCount: string;
      totalCount: string;
      emptyTitle: string;
      emptyDesc: string;
    };
    detail: {
      manageInSettings: string;
      globalParams: string;
      configureGlobalParams: string;
      listEntries: string;
      searchEntries: string;
      capabilities: string;
      previewData: string;
      previewLoading: string;
      previewEmpty: string;
      update: string;
      rollback: string;
      uninstall: string;
      engineReq: string;
      author: string;
      site: string;
      cacheDuration: string;
      paramName: string;
      paramType: string;
      paramDefault: string;
      paramCondition: string;
      addToHomeTitle: string;
      targetBoardLabel: string;
      noEntries: string;
    };
  };
  search: {
    title: string;
    modeStandard: string;
    modeAi: string;
    placeholder: string;
    aiPlaceholder: string;
    submit: string;
    aiSubmit: string;
    sourcesBtn: string;
    sourcesAll: string;
    sourcesCount: string;
    selectAll: string;
    clearAll: string;
    groupBuiltin: string;
    groupLibrary: string;
    groupRexscript: string;
    noSourceSelected: string;
    filterBtn: string;
    moreFilters: string;
    resetFilters: string;
    applyFilters: string;
    cancelFilters: string;
    saveAsHomeSection: string;
    saveFilterTitle: string;
    saveFilterName: string;
    saveFilterTargetBoard: string;
    saveFilterStyle: string;
    filterSavedToast: string;
    filters: {
      type: string;
      typeAll: string;
      typeMovie: string;
      typeTv: string;
      year: string;
      yearAll: string;
      yearCustom: string;
      yearFrom: string;
      yearTo: string;
      region: string;
      language: string;
      genres: string;
      studio: string;
      sort: string;
      sortPopularity: string;
      sortRating: string;
      sortVotes: string;
      sortReleaseDate: string;
      sortRevenue: string;
      customId: string;
      customIdPlaceholder: string;
      unsupportedBySource: string;
    };
    zeroQuery: {
      history: string;
      clearHistory: string;
      historyCleared: string;
      recentOpened: string;
      trending: string;
      today: string;
      thisWeek: string;
    };
    results: {
      summary: string;
      groupBySource: string;
      groupByType: string;
      movies: string;
      shows: string;
      people: string;
      emptyTitle: string;
      emptyDesc: string;
      sourceError: string;
    };
    ai: {
      analyzing: string;
      examplesTitle: string;
      examples: [string, string, string, string, string, string];
      missingTitle: string;
      missingDesc: string;
      gotoModules: string;
      backToStandard: string;
      unavailableBanner: string;
      tryStandard: string;
      reasonLabel: string;
    };
  };
  detailExtra: {
    ratings: string;
    subscribe: string;
    subscribed: string;
    unsubscribe: string;
    subscribedToast: string;
    unsubscribedToast: string;
    reminder: string;
    reminderTitle: string;
    reminderEnable: string;
    reminderTiming: string;
    reminderTimingDefault: string;
    reminderTimingAirDay: string;
    reminderTiming1hBefore: string;
    reminderOnArrival: string;
    castCrew: string;
    trailersExtras: string;
    trailer: string;
    extra: string;
    belongsToCollection: string;
    relatedRecommendations: string;
    similarTitles: string;
    person: {
      knownFor: string;
      filmography: string;
      born: string;
      birthPlace: string;
      roleAll: string;
      roleActor: string;
      roleCrew: string;
      sortYearDesc: string;
      sortRating: string;
      sortTitle: string;
      totalCredits: string;
      searchInLibraryFallback: string;
      noCredits: string;
    };
  };
  watchExtra: {
    calendar: {
      title: string;
      viewWeek: string;
      viewAgenda: string;
      today: string;
      prevWeek: string;
      nextWeek: string;
      filterAll: string;
      filterWatch: string;
      filterAnime: string;
      airsAt: string;
      aired: string;
      upcoming: string;
      reminderOn: string;
      reminderOff: string;
      emptyTitle: string;
      emptyDesc: string;
      switchToAllAnime: string;
      gotoDiscover: string;
      weekdaysShort: [string, string, string, string, string, string, string];
    };
    subscription: {
      title: string;
      refreshAll: string;
      configureSelfHosted: string;
      selfHostedBanner: string;
      selfHostedTitle: string;
      syncNow: string;
      manageService: string;
      syncedItemsCount: string;
      filterAll: string;
      filterWatching: string;
      filterCompleted: string;
      searchPlaceholder: string;
      updatedTo: string;
      nextAir: string;
      localSource: string;
      unsubscribe: string;
      unsubscribedToast: string;
      emptyTitle: string;
      emptyDesc: string;
      gotoDiscover: string;
    };
    download: {
      title: string;
      diskSummary: string;
      pauseAll: string;
      clearCompleted: string;
      tabActive: string;
      tabCompleted: string;
      playNow: string;
      showInExplorer: string;
      deleteConfirmTitle: string;
      deleteConfirmDesc: string;
      deleteLocalFileCheck: string;
      emptyTitle: string;
      emptyDesc: string;
      browseLibraries: string;
      cacheSettings: string;
    };
  };
  librariesExtra: {
    localFoldersGroup: string;
    addLocalFolder: string;
    browseFiles: string;
    openExplorer: string;
    removeFolder: string;
    removeFolderConfirmTitle: string;
    removeFolderConfirmDesc: string;
    reorderDone: string;
    reorderReset: string;
    drivembyMetrics: {
      folders: string;
      videos: string;
      matched: string;
      pending: string;
      unmatched: string;
      manageInConsole: string;
    };
    rawFiles: {
      title: string;
      viewList: string;
      viewGrid: string;
      sortName: string;
      sortModified: string;
      sortSize: string;
      filterPlaceholder: string;
      summaryCounts: string;
      colName: string;
      colType: string;
      colSize: string;
      colModified: string;
      copyRelPath: string;
      playFile: string;
      openFolder: string;
      emptyTitle: string;
      emptyDesc: string;
      goUp: string;
      noSearchResults: string;
      smbOfflineTitle: string;
      editShare: string;
      typeDirectory: string;
      typeVideo: string;
      typeSubtitle: string;
      typeImage: string;
      typeAudio: string;
      typeText: string;
      typeOther: string;
    };
  };
  myPage: {
    title: string;
    switchEnv: string;
    manageLibraries: string;
    openSettings: string;
    proDesktopBadge: string;
    statWatching: string;
    statWatchlist: string;
    statFavorites: string;
    statModulesCache: string;
    enabledModulesCount: string;
    recentWatched: string;
    noRecentWatched: string;
    quickLinks: string;
    linkHistory: string;
    linkFavorites: string;
    linkWatchlist: string;
    linkCalendar: string;
    linkLibraries: string;
    linkCache: string;
    linkInterface: string;
    linkSettings: string;
  };
  settingsPanes: {
    common: {
      resetGroup: string;
      resetConfirm: string;
      testConnection: string;
      testing: string;
      testSuccess: string;
      testFailed: string;
      secretSaved: string;
      secretClear: string;
      secretPlaceholder: string;
      phase5Note: string;
      savedToast: string;
    };
    rexPro: {
      statusTitle: string;
      statusActive: string;
      statusDesc: string;
      matrixTitle: string;
      features: {
        hdr: string;
        rexscript: string;
        boards: string;
        environments: string;
        subtitlesDanmu: string;
      };
      gotoLicensing: string;
    };
    cache: {
      totalUsed: string;
      diskFree: string;
      dataDir: string;
      autoCleanExpired: string;
      autoCleanExpiredDesc: string;
      clearBtn: string;
      clearAllSafe: string;
      clearAllSafeTitle: string;
      clearAllSafeDesc: string;
      clearProtectedTitle: string;
      clearProtectedDesc: string;
      clearedToast: string;
      maxSizeLabel: string;
      categories: {
        images: string;
        videoCache: string;
        downloads: string;
        models: string;
        mediaMetadata: string;
        scriptResults: string;
        scriptSharedCache: string;
        tempSubtitles: string;
      };
      protectedNote: string;
    };
    icloud: {
      windowsNotice: string;
      icloudToggle: string;
      icloudUnavailable: string;
      backupCardTitle: string;
      includeBoards: string;
      includeSettings: string;
      includeWatchState: string;
      lastBackup: string;
      neverBackedUp: string;
      exportBtn: string;
      importBtn: string;
      exportSuccess: string;
      importSuccess: string;
    };
    trakt: {
      connectionTitle: string;
      connectBtn: string;
      disconnectBtn: string;
      usernameLabel: string;
      tokenLabel: string;
      scopesTitle: string;
      scrobble: string;
      watched: string;
      watchlist: string;
      favorites: string;
      syncNow: string;
      needConnectHint: string;
    };
    playback: {
      startupCard: string;
      showStartupSpecHud: string;
      startupLoadingAnimation: string;
      showRemainingTime: string;
      alwaysPlayFromStart: string;
      cacheCard: string;
      demuxerCacheMb: string;
      preloadDetail: string;
      preloadNextEpisode: string;
      seekCard: string;
      exactSeek: string;
      timelinePreview: string;
      skipCard: string;
      skipIntroMode: string;
      skipCreditsMode: string;
      skipClipsMode: string;
      skipModeOff: string;
      skipModeManual: string;
      skipModeAuto: string;
      skipAutoNotice: string;
      skipNoticeBefore: string;
      skipNoticeAfter: string;
      skipNoticeNone: string;
      skipKeepManualAfterCancel: string;
      skipSourcesTitle: string;
      skipSourcesDesc: string;
    };
    pictureSound: {
      videoCard: string;
      aspectMode: string;
      aspectFit: string;
      aspectFill: string;
      aspectStretch: string;
      aspectOriginal: string;
      hdrCard: string;
      hdrMode: string;
      hdrAuto: string;
      hdrForce: string;
      hdrSdrTonemap: string;
      sdrToHdr: string;
      dynamicToneMapping: string;
      enhancement: string;
      enhanceOff: string;
      enhanceCas: string;
      enhanceAnime4kFast: string;
      enhanceAnime4kHq: string;
      dvWindowsBanner: string;
      audioCard: string;
      audioEngine: string;
      engineWasapi: string;
      engineWasapiExclusive: string;
      engineAuto: string;
      spatialAudio: string;
      preferredAudioLang: string;
      preferredSubLang: string;
      secondarySubLang: string;
      subtitleStyleCard: string;
      fontSize: string;
      color: string;
      strokeWidth: string;
      bgOpacity: string;
      positionY: string;
      imageScale: string;
      useEmbeddedStyle: string;
      hdrSubtitlePeakNits: string;
      danmuCard: string;
      danmuEnabled: string;
      danmuOpacity: string;
      danmuMaxLines: string;
      danmuLineSpacing: string;
      danmuAllowTop: string;
      danmuAllowBottom: string;
      danmuAllowScroll: string;
      danmuConvertFixed: string;
    };
    controls: {
      basicCard: string;
      seekBackwardSecs: string;
      seekForwardSecs: string;
      doubleClickFullscreen: string;
      defaultRate: string;
      longPressRate: string;
      shortcutsCard: string;
      resetShortcuts: string;
      unset: string;
      recording: string;
      clear: string;
      reservedHint: string;
      conflictPrompt: string;
      replaceConfirm: string;
      actions: Record<PlayerShortcutAction, string>;
    };
    aiSubtitles: {
      asrCard: string;
      asrModel: string;
      asrNone: string;
      sourceLang: string;
      targetLang: string;
      providerCard: string;
      translateMode: string;
      modeOff: string;
      modeSystem: string;
      modeAi: string;
      displayMode: string;
      displayTransOnly: string;
      displayOrigPlusTrans: string;
      displayTransPlusOrig: string;
      endpointUrl: string;
      modelName: string;
      apiKey: string;
      rulesCard: string;
      bilingualRules: string;
      bilingualRulesPlaceholder: string;
      usageLabel: string;
    };
    aggregatedData: {
      metadataCard: string;
      metadataLang: string;
      posterLang: string;
      logoLang: string;
      primarySource: string;
      useServerThumbnails: string;
      priorityCard: string;
      aggregationPriority: string;
      sourceSortOrder: string;
      sortQuality: string;
      sortBitrate: string;
      sortSize: string;
      sortName: string;
      sortOrigin: string;
      providerDrivemby: string;
      providerTmdb: string;
      providerRexscript: string;
    };
    interfacePane: {
      appearanceCard: string;
      motionCard: string;
      reducedMotion: string;
      reducedMotionSystem: string;
      reducedMotionOn: string;
      reducedMotionOff: string;
      reducedTransparency: string;
      reducedTransparencyDesc: string;
      restoreLastTab: string;
      mediaCard: string;
      heroArtworkMode: string;
      heroAuto: string;
      heroBackdrop: string;
      heroTextless: string;
      trailerAutoplay: string;
      trailerOff: string;
      trailerMuted: string;
      trailerOn: string;
      iconPack: string;
      iconDefault: string;
      iconMinimal: string;
      iconClassic: string;
      showResourceBadges: string;
      homeSidebarCard: string;
      lockHomeBoard: string;
      lockHomeBoardDesc: string;
      sidebarConfigTitle: string;
      resetSidebar: string;
    };
    reminders: {
      masterCard: string;
      enabled: string;
      defaultTime: string;
      advanceMinutes: string;
      notifyOnAirDate: string;
      notifyOnLibraryArrival: string;
      sendTest: string;
      testSentToast: string;
      listCard: string;
      emptyList: string;
      dismiss: string;
    };
    reverseProxy: {
      enabledLabel: string;
      securityBanner: string;
      listCard: string;
      addProxy: string;
      nameLabel: string;
      urlLabel: string;
      urlPlaceholder: string;
      usernameLabel: string;
      passwordLabel: string;
      applyToExternalLabel: string;
      applyToExternalDesc: string;
      externalBadge: string;
      bindingsCard: string;
      directConnection: string;
      emptyProxies: string;
    };
    selfHostedSub: {
      enabledLabel: string;
      connectionCard: string;
      endpointUrl: string;
      authMode: string;
      authToken: string;
      authPassword: string;
      username: string;
      secretLabel: string;
      otpLabel: string;
      otpPlaceholder: string;
      verifyBtn: string;
      syncCard: string;
      syncUnsubscribe: string;
      syncNow: string;
      disconnectBtn: string;
    };
    proLicensing: {
      deviceCard: string;
      deviceName: string;
      deviceId: string;
      statusLabel: string;
      desktopFullBadge: string;
      licenseCard: string;
      licenseKeyLabel: string;
      redeemBtn: string;
      ordersCard: string;
      ordersEmpty: string;
    };
    feedback: {
      formCard: string;
      categoryLabel: string;
      catBug: string;
      catFeature: string;
      catPlayback: string;
      catUi: string;
      catOther: string;
      titleLabel: string;
      titlePlaceholder: string;
      contentLabel: string;
      contentPlaceholder: string;
      contactLabel: string;
      includeDiagnostics: string;
      submitLocal: string;
      exportDiagnostics: string;
      openFeedbackPage: string;
      historyCard: string;
      emptyHistory: string;
      savedToast: string;
    };
    onboarding: {
      highlightsTitle: string;
      disclaimerTitle: string;
      disclaimerText: string;
      step1Title: string;
      step1Desc: string;
      step2Title: string;
      step2Desc: string;
      step3Title: string;
      step3Desc: string;
      step4Title: string;
      step4Desc: string;
      reenterBtn: string;
    };
    about: {
      appVersion: string;
      tauriVersion: string;
      webview2Version: string;
      libmpvVersion: string;
      rexScriptVersion: string;
      checkUpdates: string;
      upToDate: string;
      updateChannel: string;
      betaChannel: string;
      stableChannel: string;
      checkingUpdates: string;
      noReleaseInChannel: string;
      updateAvailable: string;
      criticalUpdate: string;
      downloadAndInstall: string;
      updateServerUnsupported: string;
      updateUnconfigured: string;
      updateFailed: string;
      copyUpdatePortal: string;
      updatePortalCopied: string;
      updateProgress: {
        downloading: string;
        verifying: string;
        installing: string;
      };
      legalCard: string;
      diagnosticTelemetry: string;
      diagnosticTelemetryDesc: string;
      privacyPolicy: string;
      termsOfUse: string;
      openSourceLicenses: string;
      portDisclaimerTitle: string;
      portDisclaimerText: string;
      tmdbDisclaimerTitle: string;
      tmdbDisclaimerText: string;
      cliAiCard: string;
      cliAiDesc: string;
    };
  };
  errorsExtra: {
    settingsUnknownKey: string;
    shortcutReserved: string;
    shortcutConflict: string;
    envCannotDeleteLast: string;
    envAvatarInvalid: string;
    boardLocked: string;
    boardSubscribedReadOnly: string;
    boardCannotDeleteLast: string;
    boardImportTooLarge: string;
    boardInvalidSchema: string;
    boardUnsupportedVersion: string;
    boardPrototypePollution: string;
    localFolderDriveRoot: string;
    localFolderSystemDir: string;
    localFolderReparse: string;
    rawFilesOutsideRoot: string;
    rawFilesUnsupportedMedia: string;
    downloadActiveCannotDelete: string;
    serviceInvalidConfig: string;
    serviceTestFailed: string;
    backupInvalidFormat: string;
    cacheClearFailed: string;
  };
}

export const phase4ZhHans: Phase4Dictionary = {
  sidebar: {
    goOpen: "前往 › 打开",
    goOpenShortcut: "Ctrl+K",
    reorderBanner: "拖动或按空格+方向键排序",
    resetDefault: "恢复默认",
    doneReorder: "完成",
    ctxOpen: "打开",
    ctxHide: "隐藏此项",
    ctxMoveUp: "上移",
    ctxMoveDown: "下移",
    ctxReorder: "重新排列侧栏",
    ctxSettings: "侧栏设置…",
    hiddenBadge: "已隐藏",
    updateAvailable: "更新可用 v{version}",
    visAuto: "自动",
    visShow: "始终显示",
    visHide: "始终隐藏",
    homeCannotHide: "首页不可隐藏",
    dragAnnouncements: {
      grabbed: "已抓取，按上下键移动，回车确认，Esc 取消",
      movedUp: "已上移一位",
      movedDown: "已下移一位",
      committed: "排序已保存",
      cancelled: "已取消重排",
    },
  },
  environment: {
    sectionTitle: "观影环境",
    boardsSectionTitle: "当前首页配置",
    newEnv: "新建观影环境",
    editEnv: "编辑观影环境",
    deleteEnv: "删除环境",
    deleteConfirmTitle: "删除观影环境「{name}」？",
    deleteConfirmDesc: "该环境下的全部首页画板配置与搜索历史也将一并移除，媒体库账号不受影响。",
    cannotDeleteLast: "至少保留 1 个观影环境",
    nameLabel: "环境名称",
    namePlaceholder: "例如：客厅投影、个人追番",
    nameRequired: "请输入环境名称",
    defaultBoardLabel: "默认首页配置",
    avatarTabPreset: "预设头像",
    avatarTabCustom: "自定义图片",
    customGlyphLabel: "自定义印章字符（1–2 字）",
    customGlyphPlaceholder: "例如：影、R、★",
    pickCustomAvatar: "选择本地图片",
    clearCustomAvatar: "清除自定义图片",
    customAvatarHint: "仅支持 PNG / JPEG / WebP 栅格图（≤ 2 MiB），自动裁切至 ≤ 512×512。",
    avatarCategories: {
      cinema: "影院几何",
      atmosphere: "氛围意象",
      badge: "几何徽章",
      stamp: "字符印章",
    },
    editCurrentHome: "编辑当前首页",
    manageConfigs: "管理配置…",
    importConfig: "导入配置…",
    switchedToast: "已切换至「{name}」",
    createdToast: "已创建观影环境「{name}」",
    updatedToast: "观影环境已更新",
    deletedToast: "已删除观影环境",
  },
  commandPalette: {
    placeholder: "前往页面、切换首页、环境或执行动作…",
    escHint: "Esc",
    empty: "没有找到匹配的页面或动作",
    groupPages: "前往页面",
    groupBoards: "切换首页配置",
    groupEnvironments: "切换观影环境",
    groupActions: "快捷动作",
    hiddenTag: "已隐藏",
    actionQuickPlay: "快捷播放本地文件 / 链接…",
    actionEditHome: "编辑当前首页",
    actionManageBoards: "管理首页配置",
    actionImportBoard: "导入首页配置",
    actionOpenSettings: "打开设置窗口",
    actionToggleTheme: "切换浅色 / 深色主题",
    actionToggleLocale: "切换中 / 英文界面",
    quickPlayTitle: "快捷播放本地文件或链接",
    quickPlaySubtitle: "输入本机视频文件路径或直链 URL，立即在独立播放器中打开。",
    quickPlayPlaceholder: "例如 D:\\Videos\\movie.mkv 或 https://…",
    quickPlaySubmit: "立即播放",
  },
  board: {
    styles: {
      banner: { label: "焦点推荐 - 横幅", desc: "宽幅轮播或单焦点推荐横幅" },
      stack: { label: "堆叠列表", desc: "多图拼接专题合集卡片" },
      stackEditorial: { label: "专题组合", desc: "2:1 左侧主图 + 右侧双辅图组合" },
      posterCollage: { label: "海报拼贴 - 超大", desc: "4×4 或 4×2 整栏竖海报拼贴" },
      cover: { label: "内容封面", desc: "纯净竖版或宽版频道封面卡" },
      list: { label: "排行列表", desc: "3×3 / 4×4 多列带缩略图排行" },
      listCompact: { label: "排行榜 - 紧凑", desc: "56px 紧凑单行榜单" },
      posterWall: { label: "海报墙 - 双排", desc: "两排横向滚动海报墙" },
      backdropFeature: { label: "横图焦点", desc: "16:9 大横图附简介焦点轨道" },
      fullWidthBackdrop: { label: "全宽横图轨道", desc: "整栏横向 16:9 剧照轨道" },
      fullWidthPoster: { label: "全宽海报轨道", desc: "整栏单排横向 2:3 海报轨道" },
      fullWidthWatchProgress: { label: "观看进度 - 全宽", desc: "继续观看 16:9 进度缩略图轨道" },
      personRail: { label: "热门人物 - 横向", desc: "88px 圆形人物头像横向轨道" },
    },
    variants: {
      single: "单焦点",
      carousel: "轮播",
      grid2x1: "2×1",
      grid2x2: "2×2",
      grid3x2: "3×2",
      grid4x4: "4×4",
      grid4x2: "4×2 紧凑",
      portrait: "竖版 2:3",
      wide: "宽版 16:9",
      grid3x3: "3×3",
      col1: "单列",
      col2: "双列",
      standard: "标准",
      large: "大尺寸",
    },
    editor: {
      editingTitle: "正在编辑「{name}」",
      unsavedDot: "有未保存更改",
      addSection: "添加区块",
      resetOriginal: "恢复原状",
      discardTitle: "放弃首页修改？",
      discardDesc: "当前草稿中有尚未保存的布局更改，放弃后将恢复到编辑前的状态。",
      discardConfirm: "放弃修改",
      saveChanges: "完成",
      savedToast: "首页配置已保存",
      undo: "撤销",
      redo: "重做",
      editHome: "编辑首页",
      manageConfigs: "管理配置",
      lockedBadge: "已锁定",
      lockedHint: "此首页当前处于只读锁定状态。",
      unlockTemp: "解锁此首页",
      gotoInterfaceUnlock: "前往外观设置解锁",
      subscribedBadge: "订阅配置（只读）",
      detachBtn: "转为可编辑",
      detachTitle: "转为可编辑首页？",
      detachDesc: "转为可编辑后将停止接收来自原订阅地址的自动更新，但可自由调整区块与样式。",
      detachConfirm: "确认转换",
      sectionTitlePlaceholder: "区块标题",
      stylePickerTitle: "选择画板样式与变体",
      variantLabel: "布局变体",
      configSource: "配置数据源参数…",
      duplicateSection: "复制此区块",
      copyToOtherBoard: "复制到其他首页…",
      copiedToBoard: "已复制到「{name}」",
      deleteSection: "删除区块",
      hiddenSectionRow: "已隐藏区块（点击右侧开关恢复显示）",
      sourceDrivemby: "Drivemby",
      sourceRexscript: "RexScript",
      sourceSavedFilter: "已保存筛选",
      sourceSubscriptions: "本地订阅",
      missingModuleTitle: "模块「{widgetId}」未安装或已停用",
      missingModuleDesc: "该区块依赖的 RexScript 模块当前不可用，可前往模块管理启用或移除此区块。",
      gotoModules: "前往模块管理",
      enableModule: "一键启用",
      removeSection: "移除此区块",
      cachedBadge: "缓存",
      emptySection: "暂无内容",
      viewDetails: "查看详情",
      itemsCount: "{count} 部",
    },
    addDialog: {
      title: "添加首页区块",
      tabDrivemby: "Drivemby 媒体库",
      tabRexscript: "RexScript 模块",
      tabSavedFilters: "已保存筛选",
      presets: {
        resume: "继续观看",
        nextUp: "下一集",
        latest: "最新入库",
        movies: "电影库",
        tvshows: "剧集库",
        boxsets: "合集",
        watchlist: "待看清单",
        favorites: "我的收藏",
      },
      sectionTitleLabel: "区块标题",
      styleLabel: "画板样式",
      noModules: "暂无已启用的列表模块，请先在设置 › 模块中导入或启用。",
      noSavedFilters: "暂无已保存筛选方案，可在搜索页设置筛选后保存。",
      addButton: "添加到首页",
    },
    manageDialog: {
      title: "管理首页配置",
      newBlank: "新建空白首页",
      newDefault: "从默认模板新建",
      rename: "重命名",
      duplicate: "复制",
      lock: "锁定",
      unlock: "解锁",
      exportJson: "导出 JSON",
      exportedToast: "已导出首页配置 JSON",
      delete: "删除",
      cannotDeleteLast: "当前环境至少保留 1 个首页配置",
      syncNow: "立即同步",
      syncedToast: "订阅配置已同步",
      sectionsCount: "{count} 个区块",
    },
    importDialog: {
      title: "导入首页配置",
      tabJson: "本地 JSON 文件",
      tabUrl: "远程订阅 URL",
      jsonPlaceholder: "粘贴 .rex-home.json 配置内容…",
      selectFile: "选择 JSON 文件…",
      urlLabel: "HTTPS 订阅地址",
      urlPlaceholder: "https://example.com/home-board.json",
      nameLabel: "首页名称（可选）",
      namePlaceholder: "留空则使用配置中的名称",
      missingModulesWarning: "配置引用了 {count} 个尚未安装的模块，导入后这些区块将显示占位引导。",
      importAnyway: "仍要导入",
      importButton: "导入配置",
      subscribeButton: "订阅配置",
      importSuccess: "首页配置已导入",
    },
  },
  discover: {
    title: "发现",
    moduleBrowser: "模块浏览",
    manageModules: "管理模块",
    tabs: {
      featured: "精选",
      movies: "电影",
      tv: "剧集",
      anime: "动漫",
      trending: "趋势榜单",
      ai: "AI 发现",
    },
    officialModules: "官方与已安装模块",
    addToHome: "添加到首页",
    addedToHome: "已添加到首页「{name}」",
    tmdbKeyBanner: "配置 TMDB API Key 后即可解锁完整发现榜单与元数据。",
    configureKey: "去配置",
    noModulesTitle: "暂无可用发现模块",
    noModulesDesc: "浏览或导入 RexScript 模块（如 TMDB、Bangumi）以开启丰富的影视发现频道。",
    browser: {
      title: "模块浏览",
      searchPlaceholder: "搜索模块名称、ID 或作者…",
      sourceAll: "全部",
      sourceBundled: "官方内置",
      sourceRemote: "远程源",
      sourceLocal: "本地脚本",
      importModule: "导入模块",
      capAll: "全部能力",
      capList: "列表",
      capSearch: "搜索",
      capDetail: "详情",
      capStream: "片源",
      capSubtitle: "字幕",
      capDanmu: "弹幕",
      capAiSearch: "AI 搜索",
      statusEnabled: "已启用",
      statusDisabled: "已停用",
      statusUpdatable: "可更新",
      entryCount: "{count} 个入口",
      totalCount: "共 {count} 个模块",
      emptyTitle: "未找到匹配的模块",
      emptyDesc: "尝试调整搜索关键词或切换来源/能力筛选条件。",
    },
    detail: {
      manageInSettings: "在设置中管理",
      globalParams: "全局参数",
      configureGlobalParams: "配置全局参数",
      listEntries: "列表入口",
      searchEntries: "搜索入口",
      capabilities: "功能能力",
      previewData: "预览数据",
      previewLoading: "正在预览…",
      previewEmpty: "入口返回为空",
      update: "更新",
      rollback: "回滚版本",
      uninstall: "卸载",
      engineReq: "引擎 ≥ {ver}",
      author: "作者 {name}",
      site: "访问主页",
      cacheDuration: "缓存 {sec}s",
      paramName: "参数",
      paramType: "类型",
      paramDefault: "默认值",
      paramCondition: "联动条件",
      addToHomeTitle: "添加到首页画板",
      targetBoardLabel: "目标首页",
      noEntries: "该模块未声明此类别入口",
    },
  },
  search: {
    title: "搜索",
    modeStandard: "标准搜索",
    modeAi: "AI 搜索",
    placeholder: "搜索影片、剧集、人物或标签…",
    aiPlaceholder: "用自然语言描述你想看的内容，例如：类似《星际穿越》的硬核科幻片…",
    submit: "搜索",
    aiSubmit: "发送",
    sourcesBtn: "来源",
    sourcesAll: "全部",
    sourcesCount: "来源：{label} ({count})",
    selectAll: "全选",
    clearAll: "取消全选",
    groupBuiltin: "内置来源",
    groupLibrary: "媒体库",
    groupRexscript: "RexScript 脚本",
    noSourceSelected: "请至少选择 1 个搜索来源",
    filterBtn: "筛选",
    moreFilters: "更多筛选",
    resetFilters: "重置",
    applyFilters: "应用",
    cancelFilters: "取消",
    saveAsHomeSection: "保存为首页模块",
    saveFilterTitle: "保存筛选为首页模块",
    saveFilterName: "区块名称",
    saveFilterTargetBoard: "目标首页",
    saveFilterStyle: "画板样式",
    filterSavedToast: "已保存至首页「{name}」",
    filters: {
      type: "类型",
      typeAll: "全部",
      typeMovie: "电影",
      typeTv: "剧集",
      year: "年份",
      yearAll: "全部年份",
      yearCustom: "自定义范围",
      yearFrom: "起始年",
      yearTo: "结束年",
      region: "地区",
      language: "语言",
      genres: "分类",
      studio: "平台 / 制片",
      sort: "排序",
      sortPopularity: "热度",
      sortRating: "评分",
      sortVotes: "票数",
      sortReleaseDate: "发行日期",
      sortRevenue: "票房",
      customId: "自定义 ID",
      customIdPlaceholder: "例如 tmdb:603",
      unsupportedBySource: "当前所选来源不支持此筛选维度",
    },
    zeroQuery: {
      history: "搜索历史",
      clearHistory: "清空历史",
      historyCleared: "搜索历史已清空",
      recentOpened: "最近打开",
      trending: "热门与趋势",
      today: "本日",
      thisWeek: "本周",
    },
    results: {
      summary: "共找到 {count} 条结果",
      groupBySource: "按来源分组",
      groupByType: "按类型分组",
      movies: "影片",
      shows: "剧集",
      people: "人物",
      emptyTitle: "没有找到相关结果",
      emptyDesc: "尝试换一个关键词、放宽筛选条件或勾选更多搜索来源。",
      sourceError: "来源「{name}」搜索失败",
    },
    ai: {
      analyzing: "AI 正在理解你的观影意图并匹配片单…",
      examplesTitle: "试试这样问",
      examples: [
        "类似《银翼杀手 2049》的赛博朋克科幻片",
        "高分反转悬疑迷你剧，集数不超过 10 集",
        "轻松下饭的日本日常治愈番",
        "诺兰风格的烧脑时间循环电影",
        "适合周末全家观看的高分动画电影",
        "2020 年以后的高分犯罪纪录片",
      ],
      missingTitle: "尚未启用 AI 搜索模块",
      missingDesc: "AI 自然语言搜索依赖官方 rex.nlsearch 模块。请前往模块管理导入或启用后再试。",
      gotoModules: "前往模块管理",
      backToStandard: "切回标准搜索",
      unavailableBanner: "AI 搜索服务暂时不可用，你可以重试或使用相同描述执行标准搜索。",
      tryStandard: "尝试标准搜索",
      reasonLabel: "推荐理由",
    },
  },
  detailExtra: {
    ratings: "多源评分",
    subscribe: "订阅追更",
    subscribed: "已订阅",
    unsubscribe: "取消订阅",
    subscribedToast: "已加入追更订阅",
    unsubscribedToast: "已取消订阅",
    reminder: "剧集提醒",
    reminderTitle: "剧集开播提醒",
    reminderEnable: "开启此剧开播提醒",
    reminderTiming: "提醒时机",
    reminderTimingDefault: "继承全局默认",
    reminderTimingAirDay: "播出当天",
    reminderTiming1hBefore: "提前 1 小时",
    reminderOnArrival: "入库时提醒",
    castCrew: "演职员",
    trailersExtras: "预告与特辑",
    trailer: "预告片",
    extra: "特辑",
    belongsToCollection: "所属合集",
    relatedRecommendations: "相关推荐",
    similarTitles: "相似作品",
    person: {
      knownFor: "代表作",
      filmography: "参演作品",
      born: "出生日期",
      birthPlace: "出生地",
      roleAll: "全部",
      roleActor: "演员",
      roleCrew: "导演与幕后",
      sortYearDesc: "年份降序",
      sortRating: "评分最高",
      sortTitle: "片名排序",
      totalCredits: "共 {count} 部作品",
      searchInLibraryFallback: "按姓名在片库中搜索",
      noCredits: "片库中暂未收录该人物的作品",
    },
  },
  watchExtra: {
    calendar: {
      title: "播出日历",
      viewWeek: "周视图",
      viewAgenda: "日程列表",
      today: "今天",
      prevWeek: "上一周",
      nextWeek: "下一周",
      filterAll: "全部",
      filterWatch: "追更与待看",
      filterAnime: "番剧表",
      airsAt: "{time} 播出",
      aired: "已更新",
      upcoming: "预告",
      reminderOn: "已开启开播提醒",
      reminderOff: "开启开播提醒",
      emptyTitle: "本周暂无播出日程",
      emptyDesc: "订阅连载剧集、加入待看清单或启用番剧模块后，更新日程将自动汇聚于此。",
      switchToAllAnime: "查看本周全部番剧",
      gotoDiscover: "前往发现页",
      weekdaysShort: ["一", "二", "三", "四", "五", "六", "日"],
    },
    subscription: {
      title: "订阅",
      refreshAll: "刷新全部",
      configureSelfHosted: "配置自建服务",
      selfHostedBanner: "当前仅管理本地追更订阅；你也可以在设置中绑定自建订阅服务以实现服务端联动。",
      selfHostedTitle: "自建订阅服务",
      syncNow: "立即同步",
      manageService: "管理服务",
      syncedItemsCount: "已同步 {count} 项",
      filterAll: "全部",
      filterWatching: "连载中",
      filterCompleted: "已完结",
      searchPlaceholder: "搜索订阅剧集…",
      updatedTo: "已更新至 S{s}E{e}",
      nextAir: "下集 {date}",
      localSource: "本地订阅",
      unsubscribe: "取消订阅",
      unsubscribedToast: "已取消「{title}」的订阅",
      emptyTitle: "还没有任何订阅",
      emptyDesc: "在剧集详情页点击订阅按钮，或配置自建订阅服务即可在此集中追踪更新。",
      gotoDiscover: "前往发现页",
    },
    download: {
      title: "下载",
      diskSummary: "已用 {used}",
      pauseAll: "全部暂停",
      clearCompleted: "清理已完成",
      tabActive: "进行中",
      tabCompleted: "已完成",
      playNow: "直接播放",
      showInExplorer: "在资源管理器中显示",
      deleteConfirmTitle: "删除下载记录「{title}」？",
      deleteConfirmDesc: "删除后该记录将从下载列表中移除。",
      deleteLocalFileCheck: "同时删除本地缓存文件",
      emptyTitle: "暂无离线下载记录",
      emptyDesc: "当前在线云盘与本机 SMB 片源支持直接硬解流式播放；离线任务接入后将在此统一管理。",
      browseLibraries: "浏览资源库",
      cacheSettings: "存储与缓存设置",
    },
  },
  librariesExtra: {
    localFoldersGroup: "本地文件夹",
    addLocalFolder: "添加本地文件夹",
    browseFiles: "浏览文件",
    openExplorer: "打开资源管理器",
    removeFolder: "移除文件夹",
    removeFolderConfirmTitle: "移除本地文件夹「{name}」？",
    removeFolderConfirmDesc: "仅从 Rex 资源库中取消授权索引，不会删除硬盘上的任何原始文件。",
    reorderDone: "完成排序",
    reorderReset: "恢复默认",
    drivembyMetrics: {
      folders: "文件夹",
      videos: "视频",
      matched: "已识别",
      pending: "待识别",
      unmatched: "未匹配",
      manageInConsole: "在 Drivemby 控制台管理刮削",
    },
    rawFiles: {
      title: "原始文件",
      viewList: "列表",
      viewGrid: "缩略图",
      sortName: "名称",
      sortModified: "修改时间",
      sortSize: "大小",
      filterPlaceholder: "过滤当前目录…",
      summaryCounts: "{dirs} 个文件夹 · {files} 个文件",
      colName: "名称",
      colType: "类型",
      colSize: "大小",
      colModified: "修改时间",
      copyRelPath: "复制相对路径",
      playFile: "播放视频",
      openFolder: "打开文件夹",
      emptyTitle: "此文件夹为空",
      emptyDesc: "当前目录下没有任何可展示的子文件夹或媒体文件。",
      goUp: "返回上级",
      noSearchResults: "当前目录没有匹配「{query}」的文件",
      smbOfflineTitle: "共享暂时无法访问",
      editShare: "编辑共享凭据",
      typeDirectory: "文件夹",
      typeVideo: "视频",
      typeSubtitle: "字幕",
      typeImage: "图片",
      typeAudio: "音频",
      typeText: "文本",
      typeOther: "文件",
    },
  },
  myPage: {
    title: "我的",
    switchEnv: "切换环境",
    manageLibraries: "管理资源库",
    openSettings: "设置",
    proDesktopBadge: "桌面完整体验",
    statWatching: "在看",
    statWatchlist: "待看",
    statFavorites: "收藏",
    statModulesCache: "模块与缓存",
    enabledModulesCount: "{count} 个已启用模块",
    recentWatched: "最近观看",
    noRecentWatched: "还没有播放记录，打开任意影片开始观影吧。",
    quickLinks: "快捷入口",
    linkHistory: "播放历史",
    linkFavorites: "我的收藏",
    linkWatchlist: "待看清单",
    linkCalendar: "播出日历",
    linkLibraries: "资源库管理",
    linkCache: "存储与缓存管理",
    linkInterface: "外观与侧栏设置",
    linkSettings: "应用设置",
  },
  settingsPanes: {
    common: {
      resetGroup: "恢复本页默认",
      resetConfirm: "确定要将本页设置恢复为默认值吗？",
      testConnection: "测试连通性",
      testing: "正在测试…",
      testSuccess: "连接测试通过",
      testFailed: "连接测试失败",
      secretSaved: "已安全保存于 Windows 凭据管理器",
      secretClear: "清除已保存凭据",
      secretPlaceholder: "输入新密钥（留空保持不变）",
      phase5Note: "配置已持久化，播放器实时引擎挂载将在后续版本联调生效。",
      savedToast: "设置已保存",
    },
    rexPro: {
      statusTitle: "当前方案",
      statusActive: "Windows 桌面完整体验态",
      statusDesc: "Rex for Windows 独立桌面构建已开放全部本地播放、多环境画板与 RexScript 插件能力。",
      matrixTitle: "核心能力矩阵",
      features: {
        hdr: "libmpv 硬件解码与 HDR / Dolby Vision 动态色调映射",
        rexscript: "RexScript v0.0.6 沙箱运行时（列表、搜索、片源、字幕、弹幕）",
        boards: "13 种首页画板样式与可视化拖拽编辑器",
        environments: "多观影环境隔离与可定制侧栏布局",
        subtitlesDanmu: "双语字幕样式定制与弹幕实时渲染",
      },
      gotoLicensing: "查看 PRO 与本机授权信息",
    },
    cache: {
      totalUsed: "缓存总占用",
      diskFree: "\u78c1\u76d8\u5269\u4f59\u7a7a\u95f4 {free}",
      dataDir: "本地数据目录",
      autoCleanExpired: "自动清理过期缓存",
      autoCleanExpiredDesc: "启动时自动清理超过有效期的图片与接口缓存。",
      clearBtn: "清理",
      clearAllSafe: "一键清理全部安全缓存",
      clearAllSafeTitle: "清理全部安全缓存？",
      clearAllSafeDesc: "将清理图片缓存、视频播放缓存、元数据、脚本结果缓存与临时字幕；绝不会触碰已安装插件、插件持久存储、自定义头像或登录凭据。",
      clearProtectedTitle: "确认清理「{name}」？",
      clearProtectedDesc: "此项包含用户下载或本地模型权重，清理后需重新获取。",
      clearedToast: "已释放 {size}",
      maxSizeLabel: "容量上限",
      categories: {
        images: "图片缓存",
        videoCache: "视频播放缓存",
        downloads: "离线下载数据",
        models: "AI 语音模型",
        mediaMetadata: "媒体元数据缓存",
        scriptResults: "脚本接口结果缓存",
        scriptSharedCache: "脚本共享缓存（Widget.sharedCache）",
        tempSubtitles: "临时下载字幕",
      },
      protectedNote: "安全边界：清理操作永久排除插件持久存储（Widget.storage）、已安装脚本文件、自定义头像及用户业务数据。",
    },
    icloud: {
      windowsNotice: "Apple CloudKit / iCloud 仅限 Apple 生态设备。在 Windows 端，你可以使用下方本地快照备份与恢复（不包含任何密码或 Token）。",
      icloudToggle: "iCloud 自动同步",
      icloudUnavailable: "Windows 平台不可用",
      backupCardTitle: "本地快照备份与恢复",
      includeBoards: "包含观影环境与首页画板配置",
      includeSettings: "包含应用偏好设置（不含敏感凭据）",
      includeWatchState: "包含订阅与提醒设置",
      lastBackup: "上次备份时间",
      neverBackedUp: "尚未备份",
      exportBtn: "立即导出配置备份 (.json)",
      importBtn: "从备份文件恢复…",
      exportSuccess: "配置备份已导出",
      importSuccess: "配置备份已恢复",
    },
    trakt: {
      connectionTitle: "Trakt 账号连接",
      connectBtn: "保存并连接 Trakt",
      disconnectBtn: "断开连接",
      usernameLabel: "\u7528\u6237\u540d",
      tokenLabel: "Access Token",
      scopesTitle: "同步范围",
      scrobble: "实时上报播放进度（Scrobble）",
      watched: "同步已看记录",
      watchlist: "同步待看清单",
      favorites: "同步收藏列表",
      syncNow: "立即同步",
      needConnectHint: "请先完成 Trakt 授权连接后启用同步选项。",
    },
    playback: {
      startupCard: "起播与显示",
      showStartupSpecHud: "起播时显示媒体规格 HUD",
      startupLoadingAnimation: "起播加载动画",
      showRemainingTime: "进度条右侧显示剩余时长",
      alwaysPlayFromStart: "始终从头开始播放",
      cacheCard: "缓冲与预加载",
      demuxerCacheMb: "解复用缓冲大小",
      preloadDetail: "预加载详情页元数据",
      preloadNextEpisode: "自动预加载下一集",
      seekCard: "定位与预览",
      exactSeek: "精确帧定位（Exact Seek）",
      timelinePreview: "时间轴缩略图预览",
      skipCard: "片段跳过策略",
      skipIntroMode: "片头跳过模式",
      skipCreditsMode: "片尾跳过模式",
      skipClipsMode: "中插片段跳过模式",
      skipModeOff: "关闭",
      skipModeManual: "手动按钮",
      skipModeAuto: "自动跳过",
      skipAutoNotice: "自动跳过提示时机",
      skipNoticeBefore: "跳过前提示",
      skipNoticeAfter: "跳过后提示",
      skipNoticeNone: "静默跳过",
      skipKeepManualAfterCancel: "取消自动跳过后保留手动按钮",
      skipSourcesTitle: "跳过时间戳来源优先级",
      skipSourcesDesc: "按顺序查询并启用以下片头片尾来源。",
    },
    pictureSound: {
      videoCard: "画面与解码",
      aspectMode: "默认画面适配",
      aspectFit: "适应屏幕（Fit）",
      aspectFill: "填充裁剪（Fill）",
      aspectStretch: "拉伸铺满（Stretch）",
      aspectOriginal: "原始比例（Original）",
      hdrCard: "色彩与 HDR",
      hdrMode: "HDR 输出模式",
      hdrAuto: "自动检测",
      hdrForce: "强制 HDR 直通",
      hdrSdrTonemap: "SDR 色调映射",
      sdrToHdr: "SDR 转 HDR 增强",
      dynamicToneMapping: "动态色调映射算法",
      enhancement: "画质增强着色器",
      enhanceOff: "关闭",
      enhanceCas: "AMD CAS 锐化",
      enhanceAnime4kFast: "Anime4K 轻量",
      enhanceAnime4kHq: "Anime4K 高质量",
      dvWindowsBanner: "Windows 平台 Dolby Vision Profile 5/8 依赖 libmpv libplacebo 动态色调映射以保证色彩准确。",
      audioCard: "音频与首选语言",
      audioEngine: "音频输出引擎",
      engineWasapi: "WASAPI 共享模式",
      engineWasapiExclusive: "WASAPI 独占透传",
      engineAuto: "自动选择",
      spatialAudio: "空间音频 / 天空声道直通",
      preferredAudioLang: "首选音轨语言",
      preferredSubLang: "首选主字幕语言",
      secondarySubLang: "首选副字幕语言",
      subtitleStyleCard: "字幕外观",
      fontSize: "字幕字号",
      color: "字幕主色",
      strokeWidth: "描边宽度",
      bgOpacity: "字幕背景不透明度",
      positionY: "垂直位置",
      imageScale: "图形字幕缩放",
      useEmbeddedStyle: "优先使用内嵌 ASS 样式",
      hdrSubtitlePeakNits: "HDR 字幕峰值亮度（nits）",
      danmuCard: "弹幕偏好",
      danmuEnabled: "启用弹幕渲染",
      danmuOpacity: "弹幕不透明度",
      danmuMaxLines: "最大显示行数",
      danmuLineSpacing: "弹幕行距",
      danmuAllowTop: "允许顶部弹幕",
      danmuAllowBottom: "允许底部弹幕",
      danmuAllowScroll: "允许滚动弹幕",
      danmuConvertFixed: "固定弹幕转为滚动",
    },
    controls: {
      basicCard: "基础操控",
      seekBackwardSecs: "快退步进（秒）",
      seekForwardSecs: "快进步进（秒）",
      doubleClickFullscreen: "双击画面切换全屏",
      defaultRate: "默认播放倍速",
      longPressRate: "长按快进倍速",
      shortcutsCard: "播放快捷键（8 项动作）",
      resetShortcuts: "恢复出厂快捷键",
      unset: "未设置",
      recording: "请按下按键…",
      clear: "清除快捷键",
      reservedHint: "该键位为系统保留快捷键，不可绑定",
      conflictPrompt: "「{shortcut}」已分配给「{action}」，是否替换并清空原动作？",
      replaceConfirm: "确认替换",
      actions: {
        playPause: "播放 / 暂停",
        seekBackward: "快退",
        seekForward: "快进",
        volumeUp: "增大音量",
        volumeDown: "降低音量",
        previousEpisode: "上一集",
        nextEpisode: "下一集",
        captureFrame: "截取当前画面",
      },
    },
    aiSubtitles: {
      asrCard: "语音识别（ASR）",
      asrModel: "本地识别模型",
      asrNone: "未启用",
      sourceLang: "识别源语言",
      targetLang: "翻译目标语言",
      providerCard: "翻译服务商",
      translateMode: "翻译模式",
      modeOff: "关闭",
      modeSystem: "系统翻译",
      modeAi: "AI 大模型翻译",
      displayMode: "双语显示形式",
      displayTransOnly: "仅显示译文",
      displayOrigPlusTrans: "原文 + 译文",
      displayTransPlusOrig: "译文 + 原文",
      endpointUrl: "服务商接口 URL",
      modelName: "模型名称",
      apiKey: "API Key",
      rulesCard: "术语与双语规则",
      bilingualRules: "自定义提示词与术语表",
      bilingualRulesPlaceholder: "输入专有名词对照或翻译风格要求（最多 2000 字符）…",
      usageLabel: "本月估算用量",
    },
    aggregatedData: {
      metadataCard: "元数据与图源偏好",
      metadataLang: "元数据语言",
      posterLang: "海报语言",
      logoLang: "Logo 语言",
      primarySource: "主元数据源",
      useServerThumbnails: "优先使用服务器预处理缩略图",
      priorityCard: "聚合优先级与片源排序",
      aggregationPriority: "来源聚合优先级（可拖拽排序）",
      sourceSortOrder: "默认片源排序",
      sortQuality: "画质规格优先",
      sortBitrate: "码率最高优先",
      sortSize: "文件体积优先",
      sortName: "文件名排序",
      sortOrigin: "来源网盘优先",
      providerDrivemby: "Drivemby 媒体库",
      providerTmdb: "TMDB",
      providerRexscript: "RexScript 模块",
    },
    interfacePane: {
      appearanceCard: "主题与语言",
      motionCard: "动效与启动体验",
      reducedMotion: "减弱动态效果",
      reducedMotionSystem: "跟随系统",
      reducedMotionOn: "开启",
      reducedMotionOff: "关闭",
      reducedTransparency: "降低窗口与弹层透明度",
      reducedTransparencyDesc: "关闭毛玻璃模糊并将弹层替换为高对比实色表面。",
      restoreLastTab: "启动或切换环境时恢复上次页面",
      mediaCard: "媒体展示与图标",
      heroArtworkMode: "详情页 Hero 图源",
      heroAuto: "自动",
      heroBackdrop: "剧照横图",
      heroTextless: "无字海报",
      trailerAutoplay: "详情页预告片自动播放",
      trailerOff: "关闭",
      trailerMuted: "静音播放",
      trailerOn: "开启声音",
      iconPack: "图标风格",
      iconDefault: "默认线性",
      iconMinimal: "极简",
      iconClassic: "经典",
      showResourceBadges: "显示片源规格徽标（4K / HDR / Atmos）",
      homeSidebarCard: "首页锁定与侧栏定制",
      lockHomeBoard: "锁定首页画板布局",
      lockHomeBoardDesc: "锁定后隐藏首页编辑入口，防止误触修改布局。",
      sidebarConfigTitle: "侧栏栏目显隐与顺序",
      resetSidebar: "恢复默认侧栏",
    },
    reminders: {
      masterCard: "剧集提醒设置",
      enabled: "启用剧集更新提醒",
      defaultTime: "默认每日提醒时间（HH:MM）",
      advanceMinutes: "提前提醒时间",
      notifyOnAirDate: "剧集播出当日提醒",
      notifyOnLibraryArrival: "片库新集入库时提醒",
      sendTest: "发送测试通知",
      testSentToast: "已触发测试通知",
      listCard: "已计划提醒",
      emptyList: "暂无待触发的剧集提醒。",
      dismiss: "忽略",
    },
    reverseProxy: {
      enabledLabel: "启用媒体服务器反向代理",
      securityBanner: "代理作用域与安全隔离：绑定的媒体服务器仅经对应代理请求；开启「用于图片、TMDB 等外网请求」后，外部图片、Drivemby 图片 302 跳转、TMDB API、第三方跳过源与 RexScript 插件常规外网请求将经该代理出口（推荐 http:// 或 socks5h://，请仅配置可信代理）。视频流直连、插件大流量视频流、127.0.0.1 本机 SMB 回环代理、App 自动更新与遥测始终保持直连隔离。",
      listCard: "代理线路列表",
      addProxy: "添加代理线路",
      nameLabel: "线路名称",
      urlLabel: "代理地址（HTTP / HTTPS / SOCKS5）",
      urlPlaceholder: "http://127.0.0.1:7890 或 socks5h://192.168.1.10:7890",
      usernameLabel: "用户名（可选）",
      passwordLabel: "密码（可选，安全存储且不回显）",
      applyToExternalLabel: "用于图片、TMDB 等外网请求",
      applyToExternalDesc: "全局仅一条线路可开启；覆盖外部图片、TMDB、跳过源与 RexScript 常规网络请求。",
      externalBadge: "外网代理",
      bindingsCard: "媒体服务器线路绑定",
      directConnection: "直连（不使用代理）",
      emptyProxies: "尚未添加反向代理线路。",
    },
    selfHostedSub: {
      enabledLabel: "启用自建订阅服务",
      connectionCard: "服务连接与认证",
      endpointUrl: "服务地址（HTTPS）",
      authMode: "认证方式",
      authToken: "API Token",
      authPassword: "账号密码",
      username: "用户名",
      secretLabel: "凭据 / Token",
      otpLabel: "OTP 一次性验证码（如已开启两步验证）",
      otpPlaceholder: "6 位数字验证码",
      verifyBtn: "验证连接",
      syncCard: "同步策略",
      syncUnsubscribe: "取消订阅时同步移除服务端记录",
      syncNow: "立即同步",
      disconnectBtn: "断开并清除服务配置",
    },
    proLicensing: {
      deviceCard: "本机设备信息",
      deviceName: "设备名称",
      deviceId: "设备标识",
      statusLabel: "授权状态",
      desktopFullBadge: "桌面完整版",
      licenseCard: "授权码兑换",
      licenseKeyLabel: "授权密钥",
      redeemBtn: "保存授权码",
      ordersCard: "历史订单",
      ordersEmpty: "Windows 独立桌面构建不依赖 Apple StoreKit，暂无平台内购订单记录。",
    },
    feedback: {
      formCard: "提交问题与改进建议",
      categoryLabel: "反馈分类",
      catBug: "缺陷报告",
      catFeature: "功能建议",
      catPlayback: "播放问题",
      catUi: "界面体验",
      catOther: "其他",
      titleLabel: "标题",
      titlePlaceholder: "简明概括遇到的问题或建议",
      contentLabel: "详细说明",
      contentPlaceholder: "请描述复现步骤、期望行为及环境信息…",
      contactLabel: "联系方式（可选）",
      includeDiagnostics: "附带脱敏系统与播放器诊断信息（自动剔除全部密钥与 Token）",
      submitLocal: "保存本地反馈",
      exportDiagnostics: "导出诊断包",
      openFeedbackPage: "前往反馈页面",
      historyCard: "本地反馈记录",
      emptyHistory: "暂无历史反馈记录。",
      savedToast: "反馈记录已保存至本地数据库",
    },
    onboarding: {
      highlightsTitle: "Rex for Windows 核心亮点",
      disclaimerTitle: "非官方移植声明",
      disclaimerText: "原版 Rex 是一款 macOS / iOS / Apple TV 应用。本软件是独立实现的 Windows 移植版本，与原版 Rex 官方没有任何关联，也无意冒充官方版本；它只是同样连接 Drivemby 服务，并提供一致的使用链路，特此说明以避免不必要的纠纷。",
      step1Title: "云盘与局域网片库",
      step1Desc: "连接 Drivemby 挂载多网盘海报墙，或直连局域网 SMB 与本机媒体文件夹。",
      step2Title: "13 种自由画板与多环境",
      step2Desc: "按场景创建多个观影环境，自由编排 13 种首页画板样式并支持导入订阅。",
      step3Title: "RexScript v0.0.6 插件生态",
      step3Desc: "在沙箱中安全运行 TMDB、番剧表、弹幕、字幕与 AI 自然语言搜索模块。",
      step4Title: "原生 Win32 + libmpv 硬解",
      step4Desc: "独立低权限播放窗口配合 D3D11VA 硬解、HDR 动态映射与自定义快捷键。",
      reenterBtn: "重新进入引导",
    },
    about: {
      appVersion: "应用版本",
      tauriVersion: "Tauri 运行时",
      webview2Version: "WebView2 版本",
      libmpvVersion: "libmpv API",
      rexScriptVersion: "RexScript 引擎",
      checkUpdates: "检查更新",
      upToDate: "当前已是最新版本",
      updateChannel: "更新渠道",
      betaChannel: "测试版",
      stableChannel: "稳定版",
      checkingUpdates: "正在检查更新…",
      noReleaseInChannel: "此渠道暂无发布版本。",
      updateAvailable: "有可用更新",
      criticalUpdate: "重要更新",
      downloadAndInstall: "下载并安装",
      updateServerUnsupported: "应用内安装需要服务器启用 Windows Tauri 更新并提供 .sig 签名。可从下载门户手动更新。",
      updateUnconfigured: "此构建未嵌入 TEAM_UPDATE_TOKEN，无法检查更新。",
      updateFailed: "更新失败",
      copyUpdatePortal: "复制下载门户链接",
      updatePortalCopied: "已复制下载门户链接",
      updateProgress: {
        downloading: "正在下载更新…",
        verifying: "正在验证安装包签名…",
        installing: "正在启动安装程序…",
      },
      legalCard: "隐私、条款与致谢",
      diagnosticTelemetry: "诊断与错误遥测",
      diagnosticTelemetryDesc: "默认关闭；开启后仅上报脱敏运行日志与异常以便排查问题",
      privacyPolicy: "隐私政策",
      termsOfUse: "使用条款",
      openSourceLicenses: "开源许可致谢",
      portDisclaimerTitle: "项目说明与非官方声明",
      portDisclaimerText: "原版 Rex 是一款 macOS / iOS / Apple TV 应用。本项目是它的 Windows / Android 移植版本，与原版 Rex 官方没有任何关联，也无意冒充官方版本；它只是同样连接 Drivemby 服务，并提供与 Rex 一致的使用链路，在此说明以避免不必要的纠纷。",
      tmdbDisclaimerTitle: "TMDB 数据声明",
      tmdbDisclaimerText: "本产品使用 TMDB API，但未经 TMDB 认可或认证（This product uses the TMDB API but is not endorsed or certified by TMDB）。",
      cliAiCard: "命令行与 AI 控制（实验性）",
      cliAiDesc: "未来将提供受控 CLI 与本地 MCP 自动化接口，当前版本仅保留说明入口，不会在后台开启未授权端口。",
    },
  },
  errorsExtra: {
    settingsUnknownKey: "未知的设置项键名。",
    shortcutReserved: "该快捷键为系统保留键位，无法绑定。",
    shortcutConflict: "该快捷键与其他播放动作冲突，请先解除冲突。",
    envCannotDeleteLast: "无法删除最后一个观影环境。",
    envAvatarInvalid: "头像文件无效或超出 2 MiB 限制（仅支持 PNG/JPEG/WebP）。",
    boardLocked: "当前首页画板已锁定，请先解锁后再编辑。",
    boardSubscribedReadOnly: "订阅首页为只读状态，请先转为可编辑副本。",
    boardCannotDeleteLast: "当前环境下至少需要保留 1 个首页画板。",
    boardImportTooLarge: "导入的配置文件超过 1 MiB 体积限制。",
    boardInvalidSchema: "导入的首页配置格式不合法或包含不支持的字段。",
    boardUnsupportedVersion: "不支持的首页配置 schemaVersion 版本。",
    boardPrototypePollution: "检测到不安全的 JSON 键名，已拒绝导入。",
    localFolderDriveRoot: "出于安全限制，不允许直接添加磁盘根目录（如 C:\\）。",
    localFolderSystemDir: "出于安全限制，不允许添加系统目录或应用数据目录。",
    localFolderReparse: "不允许添加符号链接或联接点目录。",
    rawFilesOutsideRoot: "目标路径超出已授权目录范围，访问被拒绝。",
    rawFilesUnsupportedMedia: "该文件类型不在受控播放白名单中。",
    downloadActiveCannotDelete: "存在进行中的下载任务，请先暂停或取消后再清理。",
    serviceInvalidConfig: "服务配置参数不合法，请检查地址与必填项。",
    serviceTestFailed: "服务连通性测试未通过。",
    backupInvalidFormat: "备份文件格式无效或已损坏。",
    cacheClearFailed: "缓存清理过程中部分文件正被占用，请稍后重试。",
  },
};

export const phase4En: Phase4Dictionary = {
  sidebar: {
    goOpen: "Go › Open",
    goOpenShortcut: "Ctrl+K",
    reorderBanner: "Drag or press Space + Arrows to reorder",
    resetDefault: "Reset Default",
    doneReorder: "Done",
    ctxOpen: "Open",
    ctxHide: "Hide Item",
    ctxMoveUp: "Move Up",
    ctxMoveDown: "Move Down",
    ctxReorder: "Reorder Sidebar",
    ctxSettings: "Sidebar Settings…",
    hiddenBadge: "Hidden",
    updateAvailable: "Update available v{version}",
    visAuto: "Auto",
    visShow: "Always Show",
    visHide: "Always Hide",
    homeCannotHide: "Home cannot be hidden",
    dragAnnouncements: {
      grabbed: "Grabbed. Use arrow keys to move, Enter to confirm, Escape to cancel.",
      movedUp: "Moved up",
      movedDown: "Moved down",
      committed: "Order saved",
      cancelled: "Reorder cancelled",
    },
  },
  environment: {
    sectionTitle: "Viewing Environments",
    boardsSectionTitle: "Home Boards",
    newEnv: "New Environment",
    editEnv: "Edit Environment",
    deleteEnv: "Delete Environment",
    deleteConfirmTitle: "Delete environment \"{name}\"?",
    deleteConfirmDesc: "All home boards and search history in this environment will be removed. Media library accounts are unaffected.",
    cannotDeleteLast: "Keep at least 1 viewing environment",
    nameLabel: "Environment Name",
    namePlaceholder: "e.g., Living Room, Anime Night",
    nameRequired: "Environment name is required",
    defaultBoardLabel: "Default Home Board",
    avatarTabPreset: "Presets",
    avatarTabCustom: "Custom Image",
    customGlyphLabel: "Custom Stamp Glyph (1–2 chars)",
    customGlyphPlaceholder: "e.g., R, ★, 影",
    pickCustomAvatar: "Choose Local Image",
    clearCustomAvatar: "Clear Custom Image",
    customAvatarHint: "PNG / JPEG / WebP raster images only (≤ 2 MiB), resized to ≤ 512×512.",
    avatarCategories: {
      cinema: "Cinema Geometry",
      atmosphere: "Atmosphere",
      badge: "Geometric Badges",
      stamp: "Character Stamps",
    },
    editCurrentHome: "Edit Current Home",
    manageConfigs: "Manage Configs…",
    importConfig: "Import Config…",
    switchedToast: "Switched to \"{name}\"",
    createdToast: "Created environment \"{name}\"",
    updatedToast: "Environment updated",
    deletedToast: "Environment deleted",
  },
  commandPalette: {
    placeholder: "Go to page, switch home board, environment, or run action…",
    escHint: "Esc",
    empty: "No matching pages or actions",
    groupPages: "Go to Page",
    groupBoards: "Switch Home Board",
    groupEnvironments: "Switch Viewing Environment",
    groupActions: "Quick Actions",
    hiddenTag: "Hidden",
    actionQuickPlay: "Quick Play Local File / URL…",
    actionEditHome: "Edit Current Home",
    actionManageBoards: "Manage Home Configs",
    actionImportBoard: "Import Home Config",
    actionOpenSettings: "Open Settings Window",
    actionToggleTheme: "Cycle Light / Dark / System Theme",
    actionToggleLocale: "Switch Language (中文 / English)",
    quickPlayTitle: "Quick Play Local File or URL",
    quickPlaySubtitle: "Enter a local video file path or direct URL to launch in the standalone player.",
    quickPlayPlaceholder: "e.g. D:\\Videos\\movie.mkv or https://…",
    quickPlaySubmit: "Play Now",
  },
  board: {
    styles: {
      banner: { label: "Featured - Banner", desc: "Full-width hero carousel or single spotlight banner" },
      stack: { label: "Stacked List", desc: "Multi-poster collage collection cards" },
      stackEditorial: { label: "Curated Collection", desc: "2:1 primary hero with two secondary tiles" },
      posterCollage: { label: "Poster Collage - Extra Large", desc: "4×4 or 4×2 full-width portrait collage" },
      cover: { label: "Content Cover", desc: "Clean portrait or wide channel cover cards" },
      list: { label: "Rankings", desc: "3×3 / 4×4 multi-column thumbnail rankings" },
      listCompact: { label: "Rankings - Compact", desc: "56px compact single-line ranking rows" },
      posterWall: { label: "Poster Wall - Two Rows", desc: "Two-row horizontally scrolling poster wall" },
      backdropFeature: { label: "Featured Backdrop", desc: "Large 16:9 backdrop rail with synopsis" },
      fullWidthBackdrop: { label: "Full-width Backdrops", desc: "Full-width horizontal 16:9 stills rail" },
      fullWidthPoster: { label: "Full-width Posters", desc: "Single-row horizontal 2:3 poster rail" },
      fullWidthWatchProgress: { label: "Viewing Progress - Full Width", desc: "Continue watching 16:9 progress rail" },
      personRail: { label: "Popular People - Horizontal", desc: "88px circular people avatar rail" },
    },
    variants: {
      single: "Single",
      carousel: "Carousel",
      grid2x1: "2×1",
      grid2x2: "2×2",
      grid3x2: "3×2",
      grid4x4: "4×4",
      grid4x2: "4×2 Compact",
      portrait: "Portrait 2:3",
      wide: "Wide 16:9",
      grid3x3: "3×3",
      col1: "1 Column",
      col2: "2 Columns",
      standard: "Standard",
      large: "Large",
    },
    editor: {
      editingTitle: "Editing \"{name}\"",
      unsavedDot: "Unsaved changes",
      addSection: "Add Section",
      resetOriginal: "Reset",
      discardTitle: "Discard Home Changes?",
      discardDesc: "You have unsaved draft changes. Discarding will restore the board to its previous state.",
      discardConfirm: "Discard",
      saveChanges: "Done",
      savedToast: "Home board saved",
      undo: "Undo",
      redo: "Redo",
      editHome: "Edit Home",
      manageConfigs: "Manage Configs",
      lockedBadge: "Locked",
      lockedHint: "This home board is currently locked read-only.",
      unlockTemp: "Unlock Board",
      gotoInterfaceUnlock: "Unlock in Interface Settings",
      subscribedBadge: "Subscribed (Read-only)",
      detachBtn: "Make Editable",
      detachTitle: "Convert to Editable Board?",
      detachDesc: "Converting stops automatic updates from the remote subscription URL so you can edit sections freely.",
      detachConfirm: "Convert",
      sectionTitlePlaceholder: "Section title",
      stylePickerTitle: "Choose Board Style & Variant",
      variantLabel: "Layout Variant",
      configSource: "Configure Source Params…",
      duplicateSection: "Duplicate Section",
      copyToOtherBoard: "Copy to Another Home…",
      copiedToBoard: "Copied to \"{name}\"",
      deleteSection: "Delete Section",
      hiddenSectionRow: "Hidden section (toggle switch to restore)",
      sourceDrivemby: "Drivemby",
      sourceRexscript: "RexScript",
      sourceSavedFilter: "Saved Filter",
      sourceSubscriptions: "Subscriptions",
      missingModuleTitle: "Module \"{widgetId}\" not installed or disabled",
      missingModuleDesc: "This section requires a RexScript module that is currently unavailable.",
      gotoModules: "Manage Modules",
      enableModule: "Enable Module",
      removeSection: "Remove Section",
      cachedBadge: "Cached",
      emptySection: "No items available",
      viewDetails: "View Details",
      itemsCount: "{count} titles",
    },
    addDialog: {
      title: "Add Home Section",
      tabDrivemby: "Drivemby Library",
      tabRexscript: "RexScript Modules",
      tabSavedFilters: "Saved Filters",
      presets: {
        resume: "Continue Watching",
        nextUp: "Next Up",
        latest: "Recently Added",
        movies: "Movies",
        tvshows: "TV Shows",
        boxsets: "Collections",
        watchlist: "Watchlist",
        favorites: "Favorites",
      },
      sectionTitleLabel: "Section Title",
      styleLabel: "Board Style",
      noModules: "No enabled list modules. Import or enable modules in Settings › Modules first.",
      noSavedFilters: "No saved filter presets yet. Save a filter from Search first.",
      addButton: "Add to Home",
    },
    manageDialog: {
      title: "Manage Home Configs",
      newBlank: "New Blank Home",
      newDefault: "New from Template",
      rename: "Rename",
      duplicate: "Duplicate",
      lock: "Lock",
      unlock: "Unlock",
      exportJson: "Export JSON",
      exportedToast: "Home board JSON exported",
      delete: "Delete",
      cannotDeleteLast: "Keep at least 1 home board per environment",
      syncNow: "Sync Now",
      syncedToast: "Subscribed board synced",
      sectionsCount: "{count} sections",
    },
    importDialog: {
      title: "Import Home Config",
      tabJson: "Local JSON File",
      tabUrl: "Remote Subscription URL",
      jsonPlaceholder: "Paste .rex-home.json payload…",
      selectFile: "Choose JSON File…",
      urlLabel: "HTTPS Subscription URL",
      urlPlaceholder: "https://example.com/home-board.json",
      nameLabel: "Board Name (optional)",
      namePlaceholder: "Leave empty to use name from payload",
      missingModulesWarning: "This config references {count} uninstalled module(s). Missing sections will show placeholder guides.",
      importAnyway: "Import Anyway",
      importButton: "Import Config",
      subscribeButton: "Subscribe",
      importSuccess: "Home board imported",
    },
  },
  discover: {
    title: "Discover",
    moduleBrowser: "Module Browser",
    manageModules: "Manage Modules",
    tabs: {
      featured: "Featured",
      movies: "Movies",
      tv: "TV Shows",
      anime: "Anime",
      trending: "Trending",
      ai: "AI Picks",
    },
    officialModules: "Official & Installed Modules",
    addToHome: "Add to Home",
    addedToHome: "Added to \"{name}\"",
    tmdbKeyBanner: "Configure a TMDB API Key to unlock full discovery charts and metadata.",
    configureKey: "Configure",
    noModulesTitle: "No Discover Modules Ready",
    noModulesDesc: "Browse or import RexScript modules (such as TMDB or Bangumi) to unlock discovery channels.",
    browser: {
      title: "Module Browser",
      searchPlaceholder: "Search modules by name, ID, or author…",
      sourceAll: "All",
      sourceBundled: "Built-in",
      sourceRemote: "Remote",
      sourceLocal: "Local",
      importModule: "Import Module",
      capAll: "All Capabilities",
      capList: "List",
      capSearch: "Search",
      capDetail: "Detail",
      capStream: "Stream",
      capSubtitle: "Subtitles",
      capDanmu: "Danmu",
      capAiSearch: "AI Search",
      statusEnabled: "Enabled",
      statusDisabled: "Disabled",
      statusUpdatable: "Update",
      entryCount: "{count} entries",
      totalCount: "{count} modules",
      emptyTitle: "No matching modules",
      emptyDesc: "Try a different keyword or adjust source and capability filters.",
    },
    detail: {
      manageInSettings: "Manage in Settings",
      globalParams: "Global Parameters",
      configureGlobalParams: "Configure Global Params",
      listEntries: "List Entries",
      searchEntries: "Search Entries",
      capabilities: "Capabilities",
      previewData: "Preview Data",
      previewLoading: "Loading preview…",
      previewEmpty: "Entry returned no items",
      update: "Update",
      rollback: "Rollback",
      uninstall: "Uninstall",
      engineReq: "Engine ≥ {ver}",
      author: "By {name}",
      site: "Website",
      cacheDuration: "Cache {sec}s",
      paramName: "Param",
      paramType: "Type",
      paramDefault: "Default",
      paramCondition: "Condition",
      addToHomeTitle: "Add Entry to Home Board",
      targetBoardLabel: "Target Home Board",
      noEntries: "No entries declared in this category",
    },
  },
  search: {
    title: "Search",
    modeStandard: "Standard",
    modeAi: "AI Search",
    placeholder: "Search movies, shows, people, or tags…",
    aiPlaceholder: "Describe what you want to watch in natural language…",
    submit: "Search",
    aiSubmit: "Send",
    sourcesBtn: "Sources",
    sourcesAll: "All",
    sourcesCount: "Sources: {label} ({count})",
    selectAll: "Select All",
    clearAll: "Clear All",
    groupBuiltin: "Built-in",
    groupLibrary: "Libraries",
    groupRexscript: "RexScript Modules",
    noSourceSelected: "Select at least 1 search source",
    filterBtn: "Filters",
    moreFilters: "More Filters",
    resetFilters: "Reset",
    applyFilters: "Apply",
    cancelFilters: "Cancel",
    saveAsHomeSection: "Save as Home Section",
    saveFilterTitle: "Save Filter as Home Section",
    saveFilterName: "Section Name",
    saveFilterTargetBoard: "Target Home Board",
    saveFilterStyle: "Board Style",
    filterSavedToast: "Saved to \"{name}\"",
    filters: {
      type: "Type",
      typeAll: "All",
      typeMovie: "Movies",
      typeTv: "TV Shows",
      year: "Year",
      yearAll: "Any Year",
      yearCustom: "Custom Range",
      yearFrom: "From",
      yearTo: "To",
      region: "Region",
      language: "Language",
      genres: "Genres",
      studio: "Network / Studio",
      sort: "Sort",
      sortPopularity: "Popularity",
      sortRating: "Rating",
      sortVotes: "Votes",
      sortReleaseDate: "Release Date",
      sortRevenue: "Box Office",
      customId: "Custom ID",
      customIdPlaceholder: "e.g. tmdb:603",
      unsupportedBySource: "Not supported by the selected sources",
    },
    zeroQuery: {
      history: "Search History",
      clearHistory: "Clear History",
      historyCleared: "Search history cleared",
      recentOpened: "Recently Opened",
      trending: "Trending",
      today: "Today",
      thisWeek: "This Week",
    },
    results: {
      summary: "{count} results found",
      groupBySource: "By Source",
      groupByType: "By Type",
      movies: "Movies",
      shows: "TV Shows",
      people: "People",
      emptyTitle: "No matching results",
      emptyDesc: "Try another keyword, relax filters, or enable additional search sources.",
      sourceError: "Source \"{name}\" failed",
    },
    ai: {
      analyzing: "AI is analyzing your prompt and finding matches…",
      examplesTitle: "Try asking",
      examples: [
        "Cyberpunk sci-fi movies similar to Blade Runner 2049",
        "High-rated twist thriller miniseries under 10 episodes",
        "Cozy slice-of-life Japanese anime",
        "Mind-bending time loop films like Nolan",
        "Acclaimed animated movies for a weekend family night",
        "Top-rated crime documentaries released after 2020",
      ],
      missingTitle: "AI Search Module Not Enabled",
      missingDesc: "AI natural-language search requires the official rex.nlsearch module. Enable or import it in Modules settings.",
      gotoModules: "Open Modules Settings",
      backToStandard: "Switch to Standard Search",
      unavailableBanner: "AI search service is temporarily unavailable. Retry or try Standard Search with the same text.",
      tryStandard: "Try Standard Search",
      reasonLabel: "Why it matches",
    },
  },
  detailExtra: {
    ratings: "Ratings",
    subscribe: "Subscribe",
    subscribed: "Subscribed",
    unsubscribe: "Unsubscribe",
    subscribedToast: "Added to Subscriptions",
    unsubscribedToast: "Removed from Subscriptions",
    reminder: "Episode Reminder",
    reminderTitle: "Episode Air Reminder",
    reminderEnable: "Notify when new episodes air",
    reminderTiming: "Reminder Timing",
    reminderTimingDefault: "Use global default",
    reminderTimingAirDay: "On air date",
    reminderTiming1hBefore: "1 hour before",
    reminderOnArrival: "Notify when added to library",
    castCrew: "Cast & Crew",
    trailersExtras: "Trailers & Extras",
    trailer: "Trailer",
    extra: "Extra",
    belongsToCollection: "Part of Collection",
    relatedRecommendations: "Recommended",
    similarTitles: "Similar Titles",
    person: {
      knownFor: "Known For",
      filmography: "Filmography",
      born: "Born",
      birthPlace: "Place of Birth",
      roleAll: "All",
      roleActor: "Acting",
      roleCrew: "Directing & Crew",
      sortYearDesc: "Newest First",
      sortRating: "Highest Rated",
      sortTitle: "Title A–Z",
      totalCredits: "{count} credits",
      searchInLibraryFallback: "Search library by name",
      noCredits: "No matching titles found in your libraries",
    },
  },
  watchExtra: {
    calendar: {
      title: "Calendar",
      viewWeek: "Week",
      viewAgenda: "Agenda",
      today: "Today",
      prevWeek: "Previous Week",
      nextWeek: "Next Week",
      filterAll: "All",
      filterWatch: "Following & Watchlist",
      filterAnime: "Anime Schedule",
      airsAt: "Airs {time}",
      aired: "Aired",
      upcoming: "Upcoming",
      reminderOn: "Reminder enabled",
      reminderOff: "Enable reminder",
      emptyTitle: "No episodes scheduled this week",
      emptyDesc: "Subscribe to ongoing shows, add to your watchlist, or enable an anime module to see upcoming air dates.",
      switchToAllAnime: "View Weekly Anime Schedule",
      gotoDiscover: "Go to Discover",
      weekdaysShort: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    },
    subscription: {
      title: "Subscription",
      refreshAll: "Refresh All",
      configureSelfHosted: "Configure Self-hosted",
      selfHostedBanner: "Managing local subscriptions. You can also bind a self-hosted subscription service in Settings.",
      selfHostedTitle: "Self-hosted Subscription Service",
      syncNow: "Sync Now",
      manageService: "Manage Service",
      syncedItemsCount: "{count} synced",
      filterAll: "All",
      filterWatching: "Ongoing",
      filterCompleted: "Completed",
      searchPlaceholder: "Filter subscriptions…",
      updatedTo: "Updated to S{s}E{e}",
      nextAir: "Next {date}",
      localSource: "Local",
      unsubscribe: "Unsubscribe",
      unsubscribedToast: "Unsubscribed from \"{title}\"",
      emptyTitle: "No subscriptions yet",
      emptyDesc: "Subscribe to shows from any detail page or connect a self-hosted subscription service.",
      gotoDiscover: "Explore Discover",
    },
    download: {
      title: "Download",
      diskSummary: "Used {used}",
      pauseAll: "Pause All",
      clearCompleted: "Clear Completed",
      tabActive: "Active",
      tabCompleted: "Completed",
      playNow: "Play Now",
      showInExplorer: "Show in Explorer",
      deleteConfirmTitle: "Delete download \"{title}\"?",
      deleteConfirmDesc: "This removes the entry from your downloads list.",
      deleteLocalFileCheck: "Also delete local cached file",
      emptyTitle: "No offline downloads yet",
      emptyDesc: "Cloud and SMB sources stream directly with hardware decoding. Offline download tasks will appear here once queued.",
      browseLibraries: "Browse Libraries",
      cacheSettings: "Cache Settings",
    },
  },
  librariesExtra: {
    localFoldersGroup: "Local Folders",
    addLocalFolder: "Add Local Folder",
    browseFiles: "Browse Files",
    openExplorer: "Open in Explorer",
    removeFolder: "Remove Folder",
    removeFolderConfirmTitle: "Remove local folder \"{name}\"?",
    removeFolderConfirmDesc: "Only removes this folder from Rex. Your files on disk remain untouched.",
    reorderDone: "Done",
    reorderReset: "Reset Order",
    drivembyMetrics: {
      folders: "Folders",
      videos: "Videos",
      matched: "Matched",
      pending: "Pending",
      unmatched: "Unmatched",
      manageInConsole: "Manage Scraping in Drivemby Console",
    },
    rawFiles: {
      title: "Raw Files",
      viewList: "List",
      viewGrid: "Thumbnails",
      sortName: "Name",
      sortModified: "Date Modified",
      sortSize: "Size",
      filterPlaceholder: "Filter current folder…",
      summaryCounts: "{dirs} folders · {files} files",
      colName: "Name",
      colType: "Type",
      colSize: "Size",
      colModified: "Modified",
      copyRelPath: "Copy Relative Path",
      playFile: "Play Video",
      openFolder: "Open Folder",
      emptyTitle: "This folder is empty",
      emptyDesc: "No subfolders or media files were found in this directory.",
      goUp: "Go Up",
      noSearchResults: "No files match \"{query}\" in this folder",
      smbOfflineTitle: "Share unreachable",
      editShare: "Edit Share Credentials",
      typeDirectory: "Folder",
      typeVideo: "Video",
      typeSubtitle: "Subtitle",
      typeImage: "Image",
      typeAudio: "Audio",
      typeText: "Text",
      typeOther: "File",
    },
  },
  myPage: {
    title: "My",
    switchEnv: "Switch Environment",
    manageLibraries: "Manage Libraries",
    openSettings: "Settings",
    proDesktopBadge: "Desktop Full Edition",
    statWatching: "Watching",
    statWatchlist: "Watchlist",
    statFavorites: "Favorites",
    statModulesCache: "Modules & Cache",
    enabledModulesCount: "{count} enabled modules",
    recentWatched: "Recently Watched",
    noRecentWatched: "No playback history yet. Start watching any title to track it here.",
    quickLinks: "Quick Access",
    linkHistory: "Playback History",
    linkFavorites: "Favorites",
    linkWatchlist: "Watchlist",
    linkCalendar: "Calendar",
    linkLibraries: "Libraries",
    linkCache: "Storage & Cache",
    linkInterface: "Interface & Sidebar",
    linkSettings: "Settings",
  },
  settingsPanes: {
    common: {
      resetGroup: "Reset Defaults",
      resetConfirm: "Reset all settings on this page to their defaults?",
      testConnection: "Test Connection",
      testing: "Testing…",
      testSuccess: "Connection succeeded",
      testFailed: "Connection failed",
      secretSaved: "Stored securely in Windows Credential Manager",
      secretClear: "Clear Saved Secret",
      secretPlaceholder: "Enter new secret (leave blank to keep)",
      phase5Note: "Preference is saved; live player engine integration activates in Phase 5.",
      savedToast: "Saved",
    },
    rexPro: {
      statusTitle: "Current Plan",
      statusActive: "Windows Desktop Full Experience",
      statusDesc: "Standalone Windows build unlocks all local playback, multi-environment boards, and RexScript capabilities.",
      matrixTitle: "Included Capabilities",
      features: {
        hdr: "libmpv hardware decoding with HDR / Dolby Vision tone mapping",
        rexscript: "RexScript v0.0.6 sandbox runtime (lists, search, streams, subtitles, danmu)",
        boards: "13 home board widget styles and visual draft editor",
        environments: "Multiple viewing environments & customizable sidebar",
        subtitlesDanmu: "Bilingual subtitle styling & real-time danmu rendering",
      },
      gotoLicensing: "View PRO & Licensing Details",
    },
    cache: {
      totalUsed: "Total Cache Used",
      diskFree: "Free disk space {free}",
      dataDir: "Local Data Directory",
      autoCleanExpired: "Auto-clean expired caches",
      autoCleanExpiredDesc: "Automatically remove expired images and API responses on startup.",
      clearBtn: "Clear",
      clearAllSafe: "Clear All Safe Caches",
      clearAllSafeTitle: "Clear All Safe Caches?",
      clearAllSafeDesc: "Clears image cache, video cache, metadata, script result cache, and temporary subtitles. Installed plugins, plugin persistent storage, custom avatars, and credentials are never touched.",
      clearProtectedTitle: "Clear \"{name}\"?",
      clearProtectedDesc: "This category contains downloads or local AI model weights that will need to be re-fetched.",
      clearedToast: "Freed {size}",
      maxSizeLabel: "Size Limit",
      categories: {
        images: "Image Cache",
        videoCache: "Video Playback Cache",
        downloads: "Offline Downloads",
        models: "AI Speech Models",
        mediaMetadata: "Media Metadata Cache",
        scriptResults: "Script Result Cache",
        scriptSharedCache: "Script Shared Cache (Widget.sharedCache)",
        tempSubtitles: "Temporary Subtitles",
      },
      protectedNote: "Protected boundary: cleanup permanently excludes Widget.storage, installed scripts, custom avatars, and user tables.",
    },
    icloud: {
      windowsNotice: "Apple CloudKit / iCloud is unavailable on Windows. Use local JSON snapshot backup and restore below (credentials are excluded).",
      icloudToggle: "iCloud Auto Sync",
      icloudUnavailable: "Unavailable on Windows",
      backupCardTitle: "Local Snapshot Backup & Restore",
      includeBoards: "Include viewing environments and home boards",
      includeSettings: "Include app preferences (no secrets)",
      includeWatchState: "Include subscriptions and reminders",
      lastBackup: "Last Backup",
      neverBackedUp: "Never",
      exportBtn: "Export Config Backup (.json)",
      importBtn: "Restore from Backup…",
      exportSuccess: "Backup exported",
      importSuccess: "Backup restored",
    },
    trakt: {
      connectionTitle: "Trakt Account",
      connectBtn: "Save & Connect Trakt",
      disconnectBtn: "Disconnect",
      usernameLabel: "Username",
      tokenLabel: "Access Token",
      scopesTitle: "Sync Scopes",
      scrobble: "Scrobble playback progress",
      watched: "Sync watched history",
      watchlist: "Sync watchlist",
      favorites: "Sync favorites",
      syncNow: "Sync Now",
      needConnectHint: "Connect your Trakt account before enabling sync scopes.",
    },
    playback: {
      startupCard: "Startup & Display",
      showStartupSpecHud: "Show startup media spec HUD",
      startupLoadingAnimation: "Startup loading animation",
      showRemainingTime: "Show remaining time on timeline",
      alwaysPlayFromStart: "Always play from start",
      cacheCard: "Buffering & Preload",
      demuxerCacheMb: "Demuxer cache size",
      preloadDetail: "Preload detail page metadata",
      preloadNextEpisode: "Preload next episode",
      seekCard: "Seeking & Preview",
      exactSeek: "Exact frame seeking",
      timelinePreview: "Timeline thumbnail preview",
      skipCard: "Segment Skipping",
      skipIntroMode: "Intro skip mode",
      skipCreditsMode: "Credits skip mode",
      skipClipsMode: "Mid-roll clips mode",
      skipModeOff: "Off",
      skipModeManual: "Manual button",
      skipModeAuto: "Auto skip",
      skipAutoNotice: "Auto-skip notice timing",
      skipNoticeBefore: "Before skip",
      skipNoticeAfter: "After skip",
      skipNoticeNone: "Silent",
      skipKeepManualAfterCancel: "Keep manual skip button after cancel",
      skipSourcesTitle: "Skip Timestamp Source Priority",
      skipSourcesDesc: "Query and enable intro/credits providers in order.",
    },
    pictureSound: {
      videoCard: "Picture & Decoding",
      aspectMode: "Default aspect ratio",
      aspectFit: "Fit",
      aspectFill: "Fill",
      aspectStretch: "Stretch",
      aspectOriginal: "Original",
      hdrCard: "Color & HDR",
      hdrMode: "HDR output mode",
      hdrAuto: "Auto",
      hdrForce: "Force HDR",
      hdrSdrTonemap: "SDR tone mapping",
      sdrToHdr: "SDR to HDR",
      dynamicToneMapping: "Dynamic tone mapping",
      enhancement: "Video enhancement shader",
      enhanceOff: "Off",
      enhanceCas: "AMD CAS Sharpen",
      enhanceAnime4kFast: "Anime4K Fast",
      enhanceAnime4kHq: "Anime4K High Quality",
      dvWindowsBanner: "On Windows, Dolby Vision Profile 5/8 uses libmpv libplacebo dynamic tone mapping for accurate color reproduction.",
      audioCard: "Audio & Preferred Languages",
      audioEngine: "Audio output engine",
      engineWasapi: "WASAPI Shared",
      engineWasapiExclusive: "WASAPI Exclusive",
      engineAuto: "Auto",
      spatialAudio: "Spatial audio / Atmos passthrough",
      preferredAudioLang: "Preferred audio language",
      preferredSubLang: "Preferred primary subtitle",
      secondarySubLang: "Secondary subtitle language",
      subtitleStyleCard: "Subtitle Appearance",
      fontSize: "Font size",
      color: "Text color",
      strokeWidth: "Outline width",
      bgOpacity: "Background opacity",
      positionY: "Vertical position",
      imageScale: "Image subtitle scale",
      useEmbeddedStyle: "Respect embedded ASS styles",
      hdrSubtitlePeakNits: "HDR subtitle peak brightness (nits)",
      danmuCard: "Danmu Preferences",
      danmuEnabled: "Enable danmu overlay",
      danmuOpacity: "Danmu opacity",
      danmuMaxLines: "Max concurrent lines",
      danmuLineSpacing: "Line spacing",
      danmuAllowTop: "Allow top comments",
      danmuAllowBottom: "Allow bottom comments",
      danmuAllowScroll: "Allow scrolling comments",
      danmuConvertFixed: "Convert fixed comments to scrolling",
    },
    controls: {
      basicCard: "Playback Controls",
      seekBackwardSecs: "Seek backward step (seconds)",
      seekForwardSecs: "Seek forward step (seconds)",
      doubleClickFullscreen: "Double-click to toggle fullscreen",
      defaultRate: "Default playback speed",
      longPressRate: "Long-press fast-forward speed",
      shortcutsCard: "Player Shortcuts (8 Actions)",
      resetShortcuts: "Reset Factory Shortcuts",
      unset: "Unset",
      recording: "Press shortcut…",
      clear: "Clear shortcut",
      reservedHint: "System-reserved shortcut cannot be bound",
      conflictPrompt: "\"{shortcut}\" is already assigned to \"{action}\". Replace and clear the previous action?",
      replaceConfirm: "Replace",
      actions: {
        playPause: "Play / Pause",
        seekBackward: "Seek Backward",
        seekForward: "Seek Forward",
        volumeUp: "Volume Up",
        volumeDown: "Volume Down",
        previousEpisode: "Previous Episode",
        nextEpisode: "Next Episode",
        captureFrame: "Capture Frame",
      },
    },
    aiSubtitles: {
      asrCard: "Speech Recognition (ASR)",
      asrModel: "Local ASR Model",
      asrNone: "Disabled",
      sourceLang: "Source Language",
      targetLang: "Target Language",
      providerCard: "Translation Provider",
      translateMode: "Translation Mode",
      modeOff: "Off",
      modeSystem: "System",
      modeAi: "AI LLM",
      displayMode: "Bilingual Display",
      displayTransOnly: "Translation only",
      displayOrigPlusTrans: "Original + Translation",
      displayTransPlusOrig: "Translation + Original",
      endpointUrl: "Provider Endpoint URL",
      modelName: "Model Name",
      apiKey: "API Key",
      rulesCard: "Glossary & Bilingual Rules",
      bilingualRules: "Custom prompt & glossary rules",
      bilingualRulesPlaceholder: "Enter custom terminology or translation style instructions (max 2000 chars)…",
      usageLabel: "Estimated Monthly Usage",
    },
    aggregatedData: {
      metadataCard: "Metadata & Artwork",
      metadataLang: "Metadata language",
      posterLang: "Poster language",
      logoLang: "Logo language",
      primarySource: "Primary metadata source",
      useServerThumbnails: "Use server pre-generated thumbnails",
      priorityCard: "Aggregation & Source Sorting",
      aggregationPriority: "Provider priority (drag to reorder)",
      sourceSortOrder: "Default media source sort",
      sortQuality: "Highest Quality",
      sortBitrate: "Highest Bitrate",
      sortSize: "File Size",
      sortName: "Name",
      sortOrigin: "Origin Drive",
      providerDrivemby: "Drivemby Library",
      providerTmdb: "TMDB",
      providerRexscript: "RexScript Modules",
    },
    interfacePane: {
      appearanceCard: "Theme & Language",
      motionCard: "Motion & Startup",
      reducedMotion: "Reduce Motion",
      reducedMotionSystem: "System",
      reducedMotionOn: "On",
      reducedMotionOff: "Off",
      reducedTransparency: "Reduce Transparency",
      reducedTransparencyDesc: "Disable glass backdrop blur and fall back to high-contrast solid panels.",
      restoreLastTab: "Restore last route on startup or environment switch",
      mediaCard: "Artwork & Icons",
      heroArtworkMode: "Detail Hero Artwork",
      heroAuto: "Auto",
      heroBackdrop: "Backdrop",
      heroTextless: "Textless Poster",
      trailerAutoplay: "Detail Trailer Autoplay",
      trailerOff: "Off",
      trailerMuted: "Muted",
      trailerOn: "With Sound",
      iconPack: "Icon Pack",
      iconDefault: "Default",
      iconMinimal: "Minimal",
      iconClassic: "Classic",
      showResourceBadges: "Show media spec badges (4K / HDR / Atmos)",
      homeSidebarCard: "Home Board & Sidebar",
      lockHomeBoard: "Lock home board layout",
      lockHomeBoardDesc: "Hide edit controls on the Home page to prevent accidental changes.",
      sidebarConfigTitle: "Sidebar Visibility & Order",
      resetSidebar: "Reset Default Sidebar",
    },
    reminders: {
      masterCard: "Episode Reminder Settings",
      enabled: "Enable episode reminders",
      defaultTime: "Default daily reminder time (HH:MM)",
      advanceMinutes: "Advance notice",
      notifyOnAirDate: "Notify on air date",
      notifyOnLibraryArrival: "Notify when episode arrives in library",
      sendTest: "Send Test Notification",
      testSentToast: "Test notification triggered",
      listCard: "Scheduled Reminders",
      emptyList: "No pending episode reminders.",
      dismiss: "Dismiss",
    },
    reverseProxy: {
      enabledLabel: "Enable Media Server Reverse Proxy",
      securityBanner: "Scope & security isolation: bound media servers route only through their assigned proxy. Enabling \"Apply to external requests\" routes external images, Drivemby image 302 redirects, TMDB API, third-party skip providers, and general RexScript egress through that proxy (http:// or socks5h:// recommended; use only trusted proxies). Direct video streams, plugin large media streams, the 127.0.0.1 SMB loopback proxy, app updates, and telemetry remain direct and isolated.",
      listCard: "Proxy Endpoints",
      addProxy: "Add Proxy",
      nameLabel: "Name",
      urlLabel: "Proxy URL (HTTP / HTTPS / SOCKS5)",
      urlPlaceholder: "http://127.0.0.1:7890 or socks5h://192.168.1.10:7890",
      usernameLabel: "Username (optional)",
      passwordLabel: "Password (optional, stored securely and never echoed)",
      applyToExternalLabel: "Apply to external requests (images, TMDB, etc.)",
      applyToExternalDesc: "Only one proxy can be active for external requests (images, TMDB, skip providers, and RexScript general requests).",
      externalBadge: "External",
      bindingsCard: "Media Server Bindings",
      directConnection: "Direct (no proxy)",
      emptyProxies: "No reverse proxy endpoints configured.",
    },
    selfHostedSub: {
      enabledLabel: "Enable Self-hosted Subscription Service",
      connectionCard: "Endpoint & Authentication",
      endpointUrl: "Service URL (HTTPS)",
      authMode: "Auth Method",
      authToken: "API Token",
      authPassword: "Username & Password",
      username: "Username",
      secretLabel: "Secret / Token",
      otpLabel: "OTP Code (if 2FA enabled)",
      otpPlaceholder: "6-digit code",
      verifyBtn: "Verify Connection",
      syncCard: "Sync Behavior",
      syncUnsubscribe: "Remove remote entry when unsubscribing",
      syncNow: "Sync Now",
      disconnectBtn: "Disconnect & Clear Service",
    },
    proLicensing: {
      deviceCard: "This Device",
      deviceName: "Device Name",
      deviceId: "Device ID",
      statusLabel: "License Status",
      desktopFullBadge: "Desktop Full",
      licenseCard: "License Activation",
      licenseKeyLabel: "License Key",
      redeemBtn: "Save License Key",
      ordersCard: "Order History",
      ordersEmpty: "Standalone Windows builds do not use Apple StoreKit; no in-app purchase orders exist.",
    },
    feedback: {
      formCard: "Send Feedback & Bug Reports",
      categoryLabel: "Category",
      catBug: "Bug",
      catFeature: "Feature",
      catPlayback: "Playback",
      catUi: "UI / UX",
      catOther: "Other",
      titleLabel: "Title",
      titlePlaceholder: "Brief summary of your issue or suggestion",
      contentLabel: "Details",
      contentPlaceholder: "Steps to reproduce, expected behavior, and context…",
      contactLabel: "Contact (optional)",
      includeDiagnostics: "Attach sanitized diagnostics (all tokens and passwords stripped)",
      submitLocal: "Save Local Feedback",
      exportDiagnostics: "Export Diagnostics",
      openFeedbackPage: "Open Feedback Portal",
      historyCard: "Local Feedback Records",
      emptyHistory: "No feedback records yet.",
      savedToast: "Feedback saved locally",
    },
    onboarding: {
      highlightsTitle: "Rex for Windows Highlights",
      disclaimerTitle: "Independent Port Notice",
      disclaimerText: "Rex is originally a macOS, iOS, and Apple TV app. This software is an independent Windows port with no affiliation to the official Rex app and no intention to impersonate it. It simply connects to the same Drivemby service and provides a matching usage workflow.",
      step1Title: "Cloud & Local Libraries",
      step1Desc: "Connect Drivemby cloud libraries, LAN SMB shares, and local media folders.",
      step2Title: "13 Board Styles & Environments",
      step2Desc: "Create isolated viewing environments and customize 13 home board layouts.",
      step3Title: "RexScript v0.0.6 Plugins",
      step3Desc: "Run TMDB, anime schedules, danmu, subtitles, and AI search modules safely in a sandbox.",
      step4Title: "Native Win32 + libmpv Hardware Decode",
      step4Desc: "Least-privilege player window with D3D11VA decoding, HDR tone mapping, and custom shortcuts.",
      reenterBtn: "Re-enter Onboarding",
    },
    about: {
      appVersion: "App Version",
      tauriVersion: "Tauri Runtime",
      webview2Version: "WebView2",
      libmpvVersion: "libmpv API",
      rexScriptVersion: "RexScript Engine",
      checkUpdates: "Check for Updates",
      upToDate: "You are up to date",
      updateChannel: "Update Channel",
      betaChannel: "Beta",
      stableChannel: "Stable",
      checkingUpdates: "Checking for updates…",
      noReleaseInChannel: "There are no releases on this channel yet.",
      updateAvailable: "Update available",
      criticalUpdate: "Critical update",
      downloadAndInstall: "Download & Install",
      updateServerUnsupported: "In-app installation requires the Windows Tauri updater and a .sig file. You can download the update from the portal.",
      updateUnconfigured: "This build has no embedded TEAM_UPDATE_TOKEN, so it cannot check for updates.",
      updateFailed: "Update failed",
      copyUpdatePortal: "Copy portal link",
      updatePortalCopied: "Portal link copied",
      updateProgress: {
        downloading: "Downloading update…",
        verifying: "Verifying installer signature…",
        installing: "Launching installer…",
      },
      legalCard: "Privacy, Terms & Open Source",
      diagnosticTelemetry: "Diagnostic Telemetry",
      diagnosticTelemetryDesc: "Off by default. Sends redacted runtime logs and errors to help diagnose issues.",
      privacyPolicy: "Privacy Policy",
      termsOfUse: "Terms of Use",
      openSourceLicenses: "Open Source Acknowledgments",
      portDisclaimerTitle: "Project & Non-Affiliation Notice",
      portDisclaimerText: "Rex is originally a macOS, iOS, and Apple TV app. This project is an independent Windows and Android port with no affiliation to the official Rex app and no intention to impersonate it. It simply connects to the same Drivemby service and provides a matching Rex usage workflow to avoid unnecessary confusion.",
      tmdbDisclaimerTitle: "TMDB Attribution",
      tmdbDisclaimerText: "This product uses the TMDB API but is not endorsed or certified by TMDB.",
      cliAiCard: "CLI & AI Control (Experimental)",
      cliAiDesc: "Controlled CLI and local MCP automation interfaces are planned for a future release. No unauthorized ports are opened.",
    },
  },
  errorsExtra: {
    settingsUnknownKey: "Unknown setting key.",
    shortcutReserved: "This shortcut is reserved by the system and cannot be bound.",
    shortcutConflict: "This shortcut conflicts with another player action.",
    envCannotDeleteLast: "Cannot delete the last viewing environment.",
    envAvatarInvalid: "Invalid avatar image or file exceeds 2 MiB (PNG/JPEG/WebP only).",
    boardLocked: "This home board is locked. Unlock it before editing.",
    boardSubscribedReadOnly: "Subscribed home boards are read-only. Convert to editable first.",
    boardCannotDeleteLast: "Keep at least one home board in this environment.",
    boardImportTooLarge: "Imported configuration exceeds the 1 MiB limit.",
    boardInvalidSchema: "Invalid home board configuration format or unsupported fields.",
    boardUnsupportedVersion: "Unsupported home board schemaVersion.",
    boardPrototypePollution: "Unsafe JSON keys detected; import rejected.",
    localFolderDriveRoot: "Drive roots (e.g. C:\\) cannot be added for security reasons.",
    localFolderSystemDir: "System or app data directories cannot be added.",
    localFolderReparse: "Symbolic links and junction points are not allowed.",
    rawFilesOutsideRoot: "Target path is outside the authorized directory root.",
    rawFilesUnsupportedMedia: "This file type is not in the allowed playback whitelist.",
    downloadActiveCannotDelete: "Pause or cancel active downloads before clearing.",
    serviceInvalidConfig: "Invalid service configuration. Check URL and required fields.",
    serviceTestFailed: "Service connectivity test failed.",
    backupInvalidFormat: "Invalid or corrupted backup file.",
    cacheClearFailed: "Some cache files are in use and could not be cleared.",
  },
};
