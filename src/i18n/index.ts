import { phase5Additional, phase5En, phase5ZhHans, type Phase5PlayerDictionary } from "@/i18n/phase5";
import {
  phase4En,
  phase4ZhHans,
  type Phase4Dictionary,
} from "@/i18n/phase4";

export type Locale = "zh-Hans" | "en";

/** Format template string with `{key}` placeholders. */
export function fmt(
  template: string,
  params?: Record<string, string | number>,
): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_, k: string) =>
    params[k] !== undefined ? String(params[k]) : `{${k}}`,
  );
}

/** Plural helper: uses `_one` for English count === 1, otherwise `_other`. */
export function plural(
  locale: Locale,
  count: number,
  one: string,
  other: string,
): string {
  const tpl = locale === "en" && count === 1 ? one : other;
  const formatted = new Intl.NumberFormat(
    locale === "zh-Hans" ? "zh-CN" : "en-US",
  ).format(count);
  return fmt(tpl, { count: formatted });
}

export interface Dictionary extends Phase4Dictionary {
  appName: string;
  phaseBadge: string;
  nav: {
    home: string;
    discover: string;
    search: string;
    watchGroup: string;
    watching: string;
    calendar: string;
    watchlist: string;
    favorites: string;
    subscription: string;
    download: string;
    manageGroup: string;
    libraries: string;
    my: string;
    settings: string;
    collapseSidebar: string;
    expandSidebar: string;
    themeLight: string;
    themeDark: string;
    themeSystem: string;
    switchLang: string;
  };
  toolbar: {
    quickSearch: string;
    openSettings: string;
    environmentDefault: string;
  };
  common: {
    retry: string;
    cancel: string;
    save: string;
    done: string;
    close: string;
    undo: string;
    back: string;
    forward: string;
    more: string;
    seeAll: string;
    refresh: string;
    copy: string;
    copied: string;
    delete: string;
    edit: string;
    add: string;
    manage: string;
    reorder: string;
    expand: string;
    collapse: string;
    optional: string;
    learnMore: string;
    loadingMore: string;
    loadMoreFailed: string;
    endOfList_other: string;
    offlineCached: string;
    phaseLater: string;
    discardConfirm: string;
    syncing: string;
  };
  time: {
    remainingMin: string;
    remainingHourMin: string;
    durationMin: string;
    durationHourMin: string;
    today: string;
    yesterday: string;
    updatedAt: string;
  };
  status: {
    connected: string;
    checking: string;
    refreshing: string;
    offline: string;
    authExpired: string;
    credentialInvalid: string;
    notConnected: string;
  };
  source: {
    baiduyun: string;
    guangyapan: string;
    pan115: string;
    smb: string;
    unknown: string;
  };
  library: {
    title: string;
    add: string;
    addDrivemby: string;
    addSmb: string;
    add115Native: string;
    alreadyConnected: string;
    group: {
      drivemby: string;
      smb: string;
      addShare: string;
    };
    empty: {
      title: string;
      desc: string;
      drivembyCardDesc: string;
      smbCardDesc: string;
    };
    drivemby: {
      browse: string;
      refresh: string;
      manage: string;
      switchLine: string;
      openConsole: string;
      signOut: string;
      deleteCatalog: string;
      signOutConfirmTitle: string;
      signOutConfirmDesc: string;
      reauth: string;
      authExpiredBanner: string;
      offlineBanner: string;
      viewMovies: string;
      viewShows: string;
      viewCollections: string;
      itemCount_one: string;
      itemCount_other: string;
      cloudSources: string;
      cloudSourcesEmpty: string;
      lastRefreshed: string;
      shareMissing: string;
    };
    smb: {
      test: string;
      testOk: string;
      edit: string;
      copyUnc: string;
      openInExplorer: string;
      remove: string;
      removeConfirmTitle: string;
      removeConfirmDesc: string;
      updateCredential: string;
      authSystem: string;
      authPassword: string;
      authGuest: string;
    };
  };
  drivemby: {
    dialog: {
      titleConnect: string;
      titleManage: string;
      subtitle: string;
      updatePasswordTitle: string;
    };
    field: {
      server: string;
      serverPrimary: string;
      serverBackupGroup: string;
      serverCustom: string;
      serverCustomPlaceholder: string;
      serverHttpWarning: string;
      allowHttpLabel: string;
      measure: string;
      lineFastest: string;
      email: string;
      emailPlaceholder: string;
      password: string;
      passwordSaved: string;
      passwordHelp: string;
      showPassword: string;
      hidePassword: string;
      name: string;
      namePlaceholder: string;
    };
    action: {
      test: string;
      connect: string;
      connecting: string;
      saveChanges: string;
      retryIn: string;
    };
    check: {
      server: string;
      serverDetail: string;
      auth: string;
      views: string;
      viewsDetail_other: string;
    };
    success: string;
    validation: {
      emailInvalid: string;
      passwordRequired: string;
      urlInvalid: string;
    };
  };
  smb: {
    dialog: {
      titleAdd: string;
      titleEdit: string;
      titleBind: string;
      bindBanner: string;
      prefilledFromDrivemby: string;
      addressParsed: string;
    };
    section: {
      server: string;
      auth: string;
      shares: string;
    };
    field: {
      host: string;
      hostPlaceholder: string;
      hostHelp: string;
      port: string;
      portHelpNonDefault: string;
      authMode: string;
      domain: string;
      domainPlaceholder: string;
      user: string;
      password: string;
      passwordSaved: string;
      credentialNote: string;
      share: string;
      sharePlaceholder: string;
      shareManual: string;
      rootPath: string;
      rootPathPlaceholder: string;
      rootPathHelp: string;
      rootPathBindHelp: string;
      displayName: string;
      aliases: string;
      aliasesPlaceholder: string;
    };
    auth: {
      systemHelp: string;
      guestHelp: string;
    };
    action: {
      listShares: string;
      browse: string;
      selectFolder: string;
      test: string;
      save: string;
      saveCount_one: string;
      saveCount_other: string;
      saveAnyway: string;
    };
    shares: {
      loading: string;
      empty: string;
      alreadyAdded: string;
    };
    check: {
      resolve: string;
      port: string;
      auth: string;
      read: string;
      seek: string;
      seekSkipped: string;
    };
    success: string;
    bindSuccess: string;
    validation: {
      hostRequired: string;
      portInvalid: string;
      shareRequired: string;
      userRequired: string;
    };
  };
  browse: {
    kind: {
      movies: string;
      tvshows: string;
      boxsets: string;
      all: string;
    };
    searchPlaceholder: string;
    sort: {
      label: string;
      sortName: string;
      dateCreated: string;
      premiereDate: string;
      productionYear: string;
      communityRating: string;
      datePlayed: string;
      asc: string;
      desc: string;
      unsupported: string;
    };
    filter: {
      all: string;
      unplayed: string;
      played: string;
      favorite: string;
      genre: string;
      genreSelected: string;
      genreSearch: string;
      filters: string;
      clear: string;
    };
    total_one: string;
    total_other: string;
    collectionBadge: string;
    collectionMeta_other: string;
    seasonsCount_one: string;
    seasonsCount_other: string;
    breadcrumbCollections: string;
    empty: {
      library: string;
      libraryDesc: string;
      filtered: string;
      search: string;
      clearSearch: string;
    };
    error: {
      title: string;
    };
    quickPlay: string;
  };
  detail: {
    play: string;
    resume: string;
    resumeRemaining: string;
    resumeAt: string;
    playEpisode: string;
    resumeEpisode: string;
    preparing: string;
    preparingSlow: string;
    retry: string;
    playFromStart: string;
    chooseSource: string;
    bindToPlay: string;
    unaired: string;
    watchlistAdd: string;
    watchlistRemove: string;
    watchlistAdded: string;
    watchlistRemoved: string;
    favoriteAdd: string;
    favoriteRemove: string;
    favoriteAdded: string;
    favoriteRemoved: string;
    markPlayed: string;
    markUnplayed: string;
    markPlayedHint: string;
    markSeriesPlayedConfirm: string;
    copyTitle: string;
    overviewExpand: string;
    overviewCollapse: string;
    source: {
      switchCount: string;
      directLink: string;
      smbLinked: string;
      pickerTitle: string;
      pickerRemember: string;
      needsBinding: string;
    };
    mediaInfo: {
      title: string;
      video: string;
      audio: string;
      subtitle: string;
    };
    shareMissing: {
      title: string;
      desc: string;
      bind: string;
      useOther: string;
      copyPath: string;
    };
    shareLinked: {
      title: string;
    };
    shareOffline: {
      title: string;
      desc: string;
      edit: string;
    };
    shareAuthFailed: {
      title: string;
      desc: string;
    };
    sharePathDenied: {
      title: string;
      adjust: string;
    };
    ticket: {
      label: string;
      no: string;
    };
    episodes: string;
    season: string;
    specials: string;
    episodeNumber: string;
    episodeRange: string;
    episodesSummary: string;
    nowWatching: string;
    upNext: string;
    airsOn: string;
    seasonEmpty: string;
    similar: string;
    error: {
      notFound: string;
      load: string;
    };
  };
  watch: {
    watching: {
      title: string;
      continue: string;
      nextUp: string;
      history: string;
    };
    menu: {
      resume: string;
      playFromStart: string;
      viewDetails: string;
      markPlayed: string;
      hideFromResume: string;
    };
    toast: {
      hidden: string;
      markedPlayed: string;
      removedWatchlist: string;
      removedFavorites: string;
      synced: string;
      syncFailed: string;
    };
    empty: {
      watching: {
        title: string;
        desc: string;
        cta: string;
      };
    };
    watchlist: {
      title: string;
      empty: {
        title: string;
        desc: string;
      };
    };
    favorites: {
      title: string;
      empty: {
        title: string;
        desc: string;
      };
    };
    sort: {
      dateAdded: string;
      title: string;
      year: string;
    };
    filter: {
      all: string;
      movies: string;
      shows: string;
    };
    remove: {
      watchlist: string;
      favorites: string;
    };
    history: {
      title: string;
      searchPlaceholder: string;
      clear: string;
      clearTitle: string;
      clearDesc: string;
      clearAll: string;
      clearBeforeToday: string;
      clearBefore7d: string;
      clearBefore30d: string;
      clearConfirm: string;
      cleared: string;
      deleted: string;
      watchedPercent: string;
      watchedAt: string;
      completed: string;
      thisDevice: string;
      resume: string;
      empty: {
        title: string;
        search: string;
      };
    };
    calendar: {
      placeholder: string;
    };
  };
  home: {
    continueWatching: string;
    latest: string;
    sectionError: string;
    onboarding: {
      title: string;
      desc: string;
      cta: string;
      secondary: string;
      link: string;
      smbOnlyNote: string;
      portNotice: string;
      feature1: string;
      feature1Desc: string;
      feature2: string;
      feature2Desc: string;
      feature3: string;
      feature3Desc: string;
    };
    libraryEmpty: {
      title: string;
      desc: string;
    };
    placeholderNotice: string;
  };
  errors: {
    network: string;
    timeout: string;
    tls: string;
    httpsRequired: string;
    authInvalid: string;
    authExpired: string;
    rateLimited: string;
    server: string;
    pluginNonPublicDns: string;
    pluginAccessDenied: string;
    unknown: string;
    smbHostUnreachable: string;
    smbPortBlocked: string;
    smbAltPortUnsupported: string;
    smbAuthFailed: string;
    smbCredentialConflict: string;
    smbGuestDenied: string;
    smbShareNotFound: string;
    smbPathNotFound: string;
    storageConflict: string;
    linkExpired: string;
    playbackFailed: string;
    noMediaSources: string;
  };
  settings: {
    windowTitle: string;
    groups: {
      general: string;
      playbackExperience: string;
      appPreferences: string;
      services: string;
      app: string;
      about: string;
    };
    items: Record<string, { label: string; desc: string }>;
    interfacePreview: {
      themeLabel: string;
      languageLabel: string;
      sidebarLabel: string;
      sidebarExpanded: string;
      sidebarCompact: string;
      placeholderBadge: string;
      syncedBadge: string;
      defaultVolumeLabel: string;
      hwdecLabel: string;
      autoSkipIntroLabel: string;
      autoSkipCreditsLabel: string;
      diagnosticSection: string;
      smbDirectUncLabel: string;
      smbDirectUncDesc: string;
      saving: string;
      saved: string;
      conflictReloaded: string;
    };
  };
  player: Phase5PlayerDictionary & {
    backToMain: string;
    defaultTitle: string;
    phaseLabel: string;
    generationLabel: string;
    loadPlaceholder: string;
    loadButton: string;
    loadDemoButton: string;
    play: string;
    pause: string;
    fullscreen: string;
    exitFullscreen: string;
    toggleHud: string;
    alwaysOnTop: string;
    close: string;
    transparentHint: string;
    hudTitle: string;
    hudEmpty: string;
    volume: string;
    seekBack: string;
    seekForward: string;
    preparing: string;
    buffering: string;
    errorTitle: string;
    errorSwitchSource: string;
    errorBindInMain: string;
    nextEpisode: string;
    transportHttp: string;
    transportSmbProxy: string;
    transportSmbUnc: string;
    transportLocal: string;
  };
}

export const dictionaries: Record<Locale, Dictionary> = {
  "zh-Hans": {
    ...phase4ZhHans,
    appName: "Rex",
    phaseBadge: "Phase 1 · Drivemby",
    nav: {
      home: "首页",
      discover: "发现",
      search: "搜索",
      watchGroup: "追剧",
      watching: "在看",
      calendar: "日历",
      watchlist: "待看",
      favorites: "收藏",
      subscription: "订阅",
      download: "下载",
      manageGroup: "管理",
      libraries: "资源库",
      my: "我的",
      settings: "设置",
      collapseSidebar: "收起侧栏",
      expandSidebar: "展开侧栏",
      themeLight: "浅色模式",
      themeDark: "深色模式",
      themeSystem: "跟随系统",
      switchLang: "English",
    },
    toolbar: {
      quickSearch: "搜索影片、剧集或片源…",
      openSettings: "设置",
      environmentDefault: "默认观影环境",
    },
    common: {
      retry: "重试",
      cancel: "取消",
      save: "保存",
      done: "完成",
      close: "关闭",
      undo: "撤销",
      back: "返回",
      forward: "前进",
      more: "更多",
      seeAll: "查看全部",
      refresh: "刷新",
      copy: "复制",
      copied: "已复制",
      delete: "删除",
      edit: "编辑",
      add: "添加",
      manage: "管理",
      reorder: "调整顺序",
      expand: "展开",
      collapse: "收起",
      optional: "可选",
      learnMore: "了解更多",
      loadingMore: "正在加载更多…",
      loadMoreFailed: "加载失败",
      endOfList_other: "已显示全部 {count} 项",
      offlineCached: "线路离线，正在显示 {time} 缓存的内容",
      phaseLater: "将在后续版本提供",
      discardConfirm: "放弃当前操作？",
      syncing: "正在同步…",
    },
    time: {
      remainingMin: "剩余 {m} 分钟",
      remainingHourMin: "剩余 {h} 小时 {m} 分",
      durationMin: "{m} 分钟",
      durationHourMin: "{h}小时{m}分",
      today: "今天",
      yesterday: "昨天",
      updatedAt: "更新于 {time}",
    },
    status: {
      connected: "已连接",
      checking: "检查中",
      refreshing: "刷新中",
      offline: "离线",
      authExpired: "认证过期",
      credentialInvalid: "凭据无效",
      notConnected: "未连接",
    },
    source: {
      baiduyun: "百度网盘",
      guangyapan: "光鸭云盘",
      pan115: "115 网盘",
      smb: "本机共享",
      unknown: "云盘",
    },
    library: {
      title: "资源库",
      add: "添加",
      addDrivemby: "连接 Drivemby",
      addSmb: "添加本机 SMB 共享",
      add115Native: "115 网盘（扫码直连）",
      alreadyConnected: "已连接",
      group: {
        drivemby: "Drivemby",
        smb: "本机共享",
        addShare: "添加共享",
      },
      empty: {
        title: "还没有添加任何资源库",
        desc: "连接 Drivemby 浏览云盘片库，或添加本机 SMB 共享以直读 NAS 中的文件。",
        drivembyCardDesc: "挂载百度网盘、光鸭云盘或 115 网盘海报墙",
        smbCardDesc: "连接局域网 NAS，通过本机安全代理无卡顿直读",
      },
      drivemby: {
        browse: "浏览片库",
        refresh: "刷新片库",
        manage: "管理连接",
        switchLine: "切换线路",
        openConsole: "打开控制台",
        signOut: "退出登录",
        deleteCatalog: "移除此资源库",
        signOutConfirmTitle: "退出 Drivemby？",
        signOutConfirmDesc: "退出后将清除本机的 Drivemby 会话，片库缓存会保留。",
        reauth: "重新登录",
        authExpiredBanner: "登录已过期，请更新连接密码后重新登录。",
        offlineBanner: "无法连接到 {line}，正在显示缓存内容。",
        viewMovies: "电影",
        viewShows: "剧集",
        viewCollections: "合集",
        itemCount_one: "{count} 部",
        itemCount_other: "{count} 部",
        cloudSources: "云盘来源",
        cloudSourcesEmpty: "支持百度网盘、光鸭云盘、115 网盘 · 在控制台绑定",
        lastRefreshed: "最后刷新 {time}",
        shareMissing: "需要绑定本机共享",
      },
      smb: {
        test: "测试连接",
        testOk: "「{name}」连接正常",
        edit: "编辑",
        copyUnc: "复制网络路径",
        openInExplorer: "在资源管理器中打开",
        remove: "移除共享",
        removeConfirmTitle: "移除「{name}」？",
        removeConfirmDesc:
          "移除后，引用此共享的 Drivemby 片源将无法在本机播放；已保存的凭据也会从 Windows 凭据管理器中删除。",
        updateCredential: "更新凭据",
        authSystem: "系统凭据",
        authPassword: "账号密码",
        authGuest: "访客",
      },
    },
    drivemby: {
      dialog: {
        titleConnect: "连接 Drivemby",
        titleManage: "管理 Drivemby 连接",
        subtitle: "使用 Drivemby 控制台中的邮箱与「播放器连接」密码登录。",
        updatePasswordTitle: "更新 Drivemby 连接密码",
      },
      field: {
        server: "服务器地址",
        serverPrimary: "官方主线路",
        serverBackupGroup: "备用线路",
        serverCustom: "自定义地址…",
        serverCustomPlaceholder: "https://example.com/emby",
        serverHttpWarning: "明文连接，凭据可能被窃听",
        allowHttpLabel: "允许局域网 HTTP 明文连接",
        measure: "测速",
        lineFastest: "最快",
        email: "邮箱",
        emailPlaceholder: "name@example.com",
        password: "连接密码",
        passwordSaved: "已保存（不修改请留空）",
        passwordHelp: "在 Drivemby 控制台「播放器连接」中查看或重置。",
        showPassword: "显示密码",
        hidePassword: "隐藏密码",
        name: "显示名称",
        namePlaceholder: "Drivemby",
      },
      action: {
        test: "测试连接",
        connect: "连接",
        connecting: "正在连接…",
        saveChanges: "保存更改",
        retryIn: "重试（{seconds}）",
      },
      check: {
        server: "服务器可达",
        serverDetail: "{name} · 版本 {version} · {ms} ms",
        auth: "账号验证",
        views: "媒体库可读取",
        viewsDetail_other: "找到 {count} 个媒体库",
      },
      success: "已连接 Drivemby",
      validation: {
        emailInvalid: "请输入有效的邮箱地址",
        passwordRequired: "请输入连接密码",
        urlInvalid: "地址需以 https:// 或 http:// 开头",
      },
    },
    smb: {
      dialog: {
        titleAdd: "添加本机 SMB 共享",
        titleEdit: "编辑 SMB 共享",
        titleBind: "绑定 Drivemby 片源所需的共享",
        bindBanner: "Drivemby 中的片源位于 {path}。添加此共享后即可在本机直接播放。",
        prefilledFromDrivemby: "来自 Drivemby",
        addressParsed: "已识别地址",
      },
      section: {
        server: "服务器",
        auth: "身份验证",
        shares: "共享",
      },
      field: {
        host: "主机",
        hostPlaceholder: "nas.local 或 192.168.1.10",
        hostHelp: "也可以直接粘贴 \\\\主机\\共享 或 smb:// 地址",
        port: "端口",
        portHelpNonDefault:
          "Phase 1 仅支持标准 SMB TCP 445 端口；自定义端口将在后续版本评估。",
        authMode: "认证方式",
        domain: "域",
        domainPlaceholder: "WORKGROUP（可选）",
        user: "用户名",
        password: "密码",
        passwordSaved: "已保存（不修改请留空）",
        credentialNote: "密码仅保存在 Windows 凭据管理器中。",
        share: "共享名",
        sharePlaceholder: "例如 Movies 或 Media",
        shareManual: "手动输入共享名",
        rootPath: "根路径",
        rootPathPlaceholder: "/（整个共享）或 /Video",
        rootPathHelp: "仅授权此路径及其子目录",
        rootPathBindHelp: "授权整个共享可让同共享下的其他片源也能播放",
        displayName: "显示名称",
        aliases: "主机别名（可选，逗号分隔）",
        aliasesPlaceholder: "例如 192.168.1.10, nas.lan",
      },
      auth: {
        systemHelp: "使用 Windows 已为该主机保存的凭据或当前登录身份。",
        guestHelp: "访客访问可能被 SMB 签名或本机安全策略阻止。",
      },
      action: {
        listShares: "列出共享",
        browse: "浏览…",
        selectFolder: "选择此文件夹",
        test: "测试连接",
        save: "保存共享",
        saveCount_one: "添加 {count} 个共享",
        saveCount_other: "添加 {count} 个共享",
        saveAnyway: "仍然保存",
      },
      shares: {
        loading: "正在读取共享列表…",
        empty: "该主机没有可访问的共享",
        alreadyAdded: "已添加",
      },
      check: {
        resolve: "解析主机",
        port: "端口可达",
        auth: "身份验证",
        read: "共享可读",
        seek: "随机读取",
        seekSkipped: "跳过 · 未找到视频文件",
      },
      success: "共享已保存",
      bindSuccess: "已绑定，可以播放了",
      validation: {
        hostRequired: "请输入主机地址",
        portInvalid: "端口范围 1–65535（Phase 1 仅支持 445）",
        shareRequired: "请输入共享名",
        userRequired: "请输入用户名",
      },
    },
    browse: {
      kind: {
        movies: "电影",
        tvshows: "剧集",
        boxsets: "合集",
        all: "全部",
      },
      searchPlaceholder: "在 {library} 中搜索",
      sort: {
        label: "排序",
        sortName: "标题",
        dateCreated: "加入日期",
        premiereDate: "发行日期",
        productionYear: "年份",
        communityRating: "评分",
        datePlayed: "最近播放",
        asc: "升序",
        desc: "降序",
        unsupported: "当前来源不支持此排序",
      },
      filter: {
        all: "全部",
        unplayed: "未看",
        played: "已看",
        favorite: "收藏",
        genre: "类型",
        genreSelected: "类型 · {first} +{rest}",
        genreSearch: "搜索类型",
        filters: "筛选",
        clear: "清除筛选",
      },
      total_one: "共 {count} 部",
      total_other: "共 {count} 部",
      collectionBadge: "合集 · {count}",
      collectionMeta_other: "合集 · {count} 部",
      seasonsCount_one: "{count} 季",
      seasonsCount_other: "{count} 季",
      breadcrumbCollections: "合集",
      empty: {
        library: "这个媒体库还没有内容",
        libraryDesc: "Drivemby 整理完成后，影片会出现在这里。",
        filtered: "没有符合条件的影片",
        search: "没有找到「{query}」",
        clearSearch: "清除搜索",
      },
      error: {
        title: "无法加载媒体库",
      },
      quickPlay: "播放",
    },
    detail: {
      play: "播放",
      resume: "继续播放",
      resumeRemaining: "继续播放 · {remaining}",
      resumeAt: "从 {time} 继续",
      playEpisode: "播放 S{s}E{e}",
      resumeEpisode: "继续 S{s}E{e} · {time}",
      preparing: "准备中…",
      preparingSlow: "仍在准备…",
      retry: "重试播放",
      playFromStart: "从头播放",
      chooseSource: "选择片源…",
      bindToPlay: "绑定共享后播放",
      unaired: "尚未播出",
      watchlistAdd: "加入待看",
      watchlistRemove: "移出待看",
      watchlistAdded: "已加入待看",
      watchlistRemoved: "已移出待看",
      favoriteAdd: "收藏",
      favoriteRemove: "取消收藏",
      favoriteAdded: "已收藏",
      favoriteRemoved: "已取消收藏",
      markPlayed: "标记已看",
      markUnplayed: "标记未看",
      markPlayedHint: "将清除续播进度",
      markSeriesPlayedConfirm: "将全部 {count} 集标记为已看？",
      copyTitle: "复制片名",
      overviewExpand: "展开",
      overviewCollapse: "收起",
      source: {
        switchCount: "切换 ({count})",
        directLink: "直链",
        smbLinked: "本机共享 · {name}",
        pickerTitle: "选择片源",
        pickerRemember: "将为此作品记住所选片源",
        needsBinding: "需绑定共享",
      },
      mediaInfo: {
        title: "媒体信息",
        video: "视频",
        audio: "音频",
        subtitle: "字幕",
      },
      shareMissing: {
        title: "需要绑定本机共享才能播放",
        desc: "此片源存储在 SMB 共享 {share} 中，本机尚未添加该共享或其凭据。",
        bind: "绑定共享",
        useOther: "使用其他片源（{count}）",
        copyPath: "复制路径",
      },
      shareLinked: {
        title: "已绑定，可以播放了",
      },
      shareOffline: {
        title: "共享暂时无法访问",
        desc: "无法连接到 {share}，请确认 NAS 已开机并与本机处于同一网络。",
        edit: "编辑共享",
      },
      shareAuthFailed: {
        title: "共享凭据无效",
        desc: "{share} 拒绝了保存的凭据。",
      },
      sharePathDenied: {
        title: "此片源不在已授权的路径内",
        adjust: "调整根路径",
      },
      ticket: {
        label: "观影凭证",
        no: "No. {no}",
      },
      episodes: "剧集",
      season: "第 {n} 季",
      specials: "特别篇",
      episodeNumber: "第 {n} 集",
      episodeRange: "第 {a}–{b} 集",
      episodesSummary: "共 {count} 集 · 已看 {played}",
      nowWatching: "正在观看",
      upNext: "下一集",
      airsOn: "{date} 播出",
      seasonEmpty: "本季暂无剧集",
      similar: "相似作品",
      error: {
        notFound: "这部作品已不在片库中",
        load: "无法加载详情",
      },
    },
    watch: {
      watching: {
        title: "在看",
        continue: "继续观看",
        nextUp: "下一集",
        history: "播放历史",
      },
      menu: {
        resume: "继续播放",
        playFromStart: "从头播放",
        viewDetails: "查看详情",
        markPlayed: "标记已看",
        hideFromResume: "从继续观看中隐藏",
      },
      toast: {
        hidden: "已从继续观看中隐藏",
        markedPlayed: "已标记为已看",
        removedWatchlist: "已从待看移除",
        removedFavorites: "已取消收藏",
        synced: "已同步",
        syncFailed: "无法同步到 Drivemby，已恢复",
      },
      empty: {
        watching: {
          title: "还没有正在观看的内容",
          desc: "开始播放后，进度会出现在这里，并在你的设备间同步。",
          cta: "浏览资源库",
        },
      },
      watchlist: {
        title: "待看",
        empty: {
          title: "待看清单是空的",
          desc: "在详情页点「待看」，把想看的作品留在这里。",
        },
      },
      favorites: {
        title: "收藏",
        empty: {
          title: "还没有收藏",
          desc: "收藏你喜欢的作品，方便随时回看。",
        },
      },
      sort: {
        dateAdded: "加入时间",
        title: "标题",
        year: "年份",
      },
      filter: {
        all: "全部",
        movies: "电影",
        shows: "剧集",
      },
      remove: {
        watchlist: "移出待看",
        favorites: "取消收藏",
      },
      history: {
        title: "播放历史",
        searchPlaceholder: "搜索历史",
        clear: "清空历史",
        clearTitle: "清空播放历史",
        clearDesc: "不会影响收藏、待看、已看状态与续播进度。",
        clearAll: "全部",
        clearBeforeToday: "今天之前",
        clearBefore7d: "7 天前",
        clearBefore30d: "30 天前",
        clearConfirm: "清空",
        cleared: "已清空",
        deleted: "已删除 1 条记录",
        watchedPercent: "观看 {p}%",
        watchedAt: "看到 {time}",
        completed: "已看完",
        thisDevice: "此设备",
        resume: "继续播放",
        empty: {
          title: "暂无播放历史",
          search: "没有匹配「{query}」的记录",
        },
      },
      calendar: {
        placeholder: "日历将在后续版本提供",
      },
    },
    home: {
      continueWatching: "继续观看",
      latest: "最新入库",
      sectionError: "此区块加载失败",
      onboarding: {
        title: "连接 Drivemby，开始你的片库",
        desc: "绑定百度网盘、光鸭云盘或 115 网盘后，Drivemby 会自动整理成带海报的媒体库；Rex 负责高清播放与进度同步。",
        cta: "连接 Drivemby",
        secondary: "添加本机共享",
        link: "什么是 Drivemby？",
        smbOnlyNote: "SMB 共享的影片需要通过 Drivemby 整理后才会出现在首页",
        portNotice:
          "说明：原版 Rex 为 macOS / iOS / Apple TV 应用。本软件为独立 Windows 移植版本，与原版 Rex 官方没有任何关联，也无意冒充官方版本；仅同样接入 Drivemby 服务并提供一致的使用链路，以避免不必要的纠纷。",
        feature1: "云盘片库",
        feature1Desc: "海报墙、剧集分季、合集",
        feature2: "本机直读",
        feature2Desc: "SMB 共享拖动不卡顿",
        feature3: "多端同步",
        feature3Desc: "续播、待看、收藏随账号同步",
      },
      libraryEmpty: {
        title: "片库还在整理中",
        desc: "在 Drivemby 控制台查看整理进度，完成后内容会自动出现。",
      },
      placeholderNotice:
        "此页面将在后续阶段开放。你可以先在资源库中连接 Drivemby 或添加本机 SMB 共享。",
    },
    errors: {
      network: "网络连接失败，请检查网络后重试。",
      timeout: "请求超时，请稍后重试。",
      tls: "无法建立安全连接（证书错误）。",
      httpsRequired: "默认要求使用 HTTPS；如需局域网 HTTP 请显式开启「允许局域网 HTTP」。",
      authInvalid: "邮箱或连接密码不正确。",
      authExpired: "登录已过期，请更新连接密码后重新登录。",
      rateLimited: "请求过于频繁，请在 {seconds} 秒后重试。",
      server: "服务器暂时不可用（{code}）。",
      pluginNonPublicDns: "插件服务器被解析到了非公网地址。若使用代理的 Fake-IP 模式，请为该域名启用真实公网 IP 解析。",
      pluginAccessDenied: "插件服务器拒绝访问（HTTP {code}）。请检查接口授权或更换服务器。",
      unknown: "出现未知错误。",
      smbHostUnreachable: "找不到主机 {host}，请检查网络与 NAS 状态。",
      smbPortBlocked: "端口 {port} 无法连接，可能被防火墙阻止。",
      smbAltPortUnsupported: "Phase 1 仅支持 TCP 445 端口的 SMB 共享。",
      smbAuthFailed: "用户名或密码不正确。",
      smbCredentialConflict: "同一主机已存在不同凭据的 Windows 会话（错误 1219），请使用相同身份或先断开旧连接。",
      smbGuestDenied: "该主机不允许访客访问，请改用账号密码。",
      smbShareNotFound: "共享 {share} 不存在或无权访问。",
      smbPathNotFound: "根路径不存在或超出已授权范围。",
      storageConflict: "配置已被其他窗口修改，已重新加载最新状态，请重试。",
      linkExpired: "播放地址已过期，正在重新获取…",
      playbackFailed: "无法播放此片源。",
      noMediaSources: "此内容暂无可播放片源。",
    },
    settings: {
      windowTitle: "Rex 设置",
      groups: {
        general: "通用",
        playbackExperience: "播放体验",
        appPreferences: "使用偏好",
        services: "服务",
        app: "应用",
        about: "关于",
      },
      items: {
        "rex-pro": { label: "Rex PRO", desc: "订阅计划、设备授权与高级权益占位区。" },
        cache: { label: "存储与缓存", desc: "图片、视频缓冲、下载、AI 模型、资源库数据占用与清理。" },
        icloud: { label: "iCloud", desc: "跨设备配置同步开关、状态、手动同步、备份及恢复。" },
        trakt: { label: "Trakt", desc: "Trakt 账号连接、授权状态、读取与观看进度上报范围。" },
        playback: {
          label: "播放",
          desc: "默认音量、硬件解码、自动跳过片头片尾与 SMB 诊断传输开关。",
        },
        "picture-sound": {
          label: "音画",
          desc: "画面适配、HDR、SDR 转 HDR、动态映射、画质增强、音频引擎、天空声道与首选语言。",
        },
        controls: {
          label: "操控",
          desc: "快退快进秒数、双击全屏、倍速预设及 8 项可录制快捷键配置。",
        },
        "ai-subtitles": {
          label: "AI 字幕",
          desc: "语音识别模型、目标语言、系统或 AI 翻译服务商、规则及用量统计。",
        },
        "aggregated-data": {
          label: "数据与资源",
          desc: "元数据、海报与 Logo 语言、来源聚合优先级、片源排序与服务器预处理缩略图。",
        },
        modules: {
          label: "模块",
          desc: "RexScript 模块文件或链接导入、模块源、启停、排序与功能类型管理。",
        },
        interface: {
          label: "外观与交互",
          desc: "主题模式、界面语言与多窗口实时同步配置。",
        },
        "episode-reminders": {
          label: "剧集提醒",
          desc: "默认提醒时间、系统通知与剧集入库提醒配置。",
        },
        "reverse-proxy": {
          label: "反向代理",
          desc: "配置自定义反代地址并绑定至媒体服务器线路。",
        },
        "self-hosted-subscriptions": {
          label: "自建服务订阅",
          desc: "开关、服务地址、账号密码或 API Token、OTP 测试与验证状态。",
        },
        "pro-licensing": {
          label: "PRO 与授权",
          desc: "账号信息、已绑定设备、权益清单与历史订单。",
        },
        feedback: {
          label: "反馈与改进",
          desc: "提交问题报告、诊断日志附件、反馈记录与会话。",
        },
        onboarding: {
          label: "重新认识 Rex",
          desc: "重新启动欢迎与基础配置引导流程。",
        },
        about: {
          label: "关于 Rex",
          desc: "应用版本信息、隐私政策、使用条款与 TMDB 数据声明。",
        },
      },
      interfacePreview: {
        themeLabel: "主题外观",
        languageLabel: "界面语言",
        sidebarLabel: "主窗口侧栏默认宽度",
        sidebarExpanded: "展开（248px）",
        sidebarCompact: "紧凑（64px）",
        placeholderBadge: "Phase 1 · 实时设置同步",
        syncedBadge: "已同步至 SQLite",
        defaultVolumeLabel: "默认音量",
        hwdecLabel: "硬件解码策略",
        autoSkipIntroLabel: "自动跳过片头",
        autoSkipCreditsLabel: "自动跳过片尾",
        diagnosticSection: "高级 / 诊断开关",
        smbDirectUncLabel: "SMB 直读 UNC 回退（诊断用）",
        smbDirectUncDesc:
          "默认关闭（使用本机 127.0.0.1 Range 代理）。仅在排查 SMB 代理兼容性时启用。",
        saving: "保存中…",
        saved: "已保存",
        conflictReloaded: "设置已由其他窗口更新，已自动刷新最新值",
      },
    },
    player: {
      ...phase5ZhHans,
      labels: phase5Additional("zh-Hans"),
      backToMain: "返回主窗口",
      defaultTitle: "Rex 播放器",
      phaseLabel: "状态",
      generationLabel: "代次",
      loadPlaceholder: "输入本地视频路径（如 D:\\Videos\\demo.mkv）或测试 URL…",
      loadButton: "打开本地/地址",
      loadDemoButton: "载入示例规格",
      play: "播放",
      pause: "暂停",
      fullscreen: "全屏",
      exitFullscreen: "退出全屏",
      toggleHud: "规格 HUD",
      alwaysOnTop: "置顶",
      close: "关闭播放器",
      transparentHint: "底层由 Win32 libmpv 渲染 · 覆层面板使用 0.88 半透明实色",
      hudTitle: "起播规格 HUD",
      hudEmpty: "尚未加载媒体",
      volume: "音量",
      seekBack: "快退 10 秒",
      seekForward: "快进 10 秒",
      preparing: "正在准备播放…",
      buffering: "缓冲中…",
      errorTitle: "播放中断",
      errorSwitchSource: "换个片源",
      errorBindInMain: "在主窗口中绑定",
      nextEpisode: "下一集",
      transportHttp: "HTTP 直链",
      transportSmbProxy: "SMB 安全代理",
      transportSmbUnc: "SMB UNC 直读",
      transportLocal: "本地文件",
    },
  },
  en: {
    ...phase4En,
    appName: "Rex",
    phaseBadge: "Phase 1 · Drivemby",
    nav: {
      home: "Home",
      discover: "Discover",
      search: "Search",
      watchGroup: "Watch",
      watching: "Watching",
      calendar: "Calendar",
      watchlist: "WatchList",
      favorites: "Favorites",
      subscription: "Subscription",
      download: "Download",
      manageGroup: "Library & Account",
      libraries: "Libraries",
      my: "My",
      settings: "Settings",
      collapseSidebar: "Collapse Sidebar",
      expandSidebar: "Expand Sidebar",
      themeLight: "Light",
      themeDark: "Dark",
      themeSystem: "System",
      switchLang: "中文",
    },
    toolbar: {
      quickSearch: "Search movies, shows, or sources…",
      openSettings: "Settings",
      environmentDefault: "Default Environment",
    },
    common: {
      retry: "Retry",
      cancel: "Cancel",
      save: "Save",
      done: "Done",
      close: "Close",
      undo: "Undo",
      back: "Back",
      forward: "Forward",
      more: "More",
      seeAll: "See All",
      refresh: "Refresh",
      copy: "Copy",
      copied: "Copied",
      delete: "Delete",
      edit: "Edit",
      add: "Add",
      manage: "Manage",
      reorder: "Reorder",
      expand: "More",
      collapse: "Less",
      optional: "Optional",
      learnMore: "Learn More",
      loadingMore: "Loading more…",
      loadMoreFailed: "Couldn't load more",
      endOfList_other: "Showing all {count} items",
      offlineCached: "Offline — showing content cached at {time}",
      phaseLater: "Coming in a later version",
      discardConfirm: "Discard this action?",
      syncing: "Syncing…",
    },
    time: {
      remainingMin: "{m}m left",
      remainingHourMin: "{h}h {m}m left",
      durationMin: "{m} min",
      durationHourMin: "{h} hr {m} min",
      today: "Today",
      yesterday: "Yesterday",
      updatedAt: "Updated {time}",
    },
    status: {
      connected: "Connected",
      checking: "Checking",
      refreshing: "Refreshing",
      offline: "Offline",
      authExpired: "Sign-in Expired",
      credentialInvalid: "Credentials Invalid",
      notConnected: "Not Connected",
    },
    source: {
      baiduyun: "Baidu Netdisk",
      guangyapan: "Guangya Cloud Drive",
      pan115: "115 Cloud",
      smb: "Local Share",
      unknown: "Cloud Drive",
    },
    library: {
      title: "Libraries",
      add: "Add",
      addDrivemby: "Connect Drivemby",
      addSmb: "Add SMB Share",
      add115Native: "115 Cloud (QR Sign-in)",
      alreadyConnected: "Connected",
      group: {
        drivemby: "Drivemby",
        smb: "Local Shares",
        addShare: "Add Share",
      },
      empty: {
        title: "No libraries yet",
        desc: "Connect Drivemby to browse your cloud library, or add an SMB share to play files from your NAS directly.",
        drivembyCardDesc: "Browse Baidu, Guangya, or 115 cloud libraries",
        smbCardDesc: "Play files from your LAN NAS via the local secure proxy",
      },
      drivemby: {
        browse: "Browse",
        refresh: "Refresh Library",
        manage: "Manage Connection",
        switchLine: "Switch Server Line",
        openConsole: "Open Console",
        signOut: "Sign Out",
        deleteCatalog: "Remove Catalog",
        signOutConfirmTitle: "Sign out of Drivemby?",
        signOutConfirmDesc:
          "This removes the Drivemby session from this device. Cached library data is kept.",
        reauth: "Sign In Again",
        authExpiredBanner:
          "Your sign-in has expired. Update your connection password to sign in again.",
        offlineBanner: "Can't reach {line}. Showing cached content.",
        viewMovies: "Movies",
        viewShows: "TV Shows",
        viewCollections: "Collections",
        itemCount_one: "{count} title",
        itemCount_other: "{count} titles",
        cloudSources: "Cloud Sources",
        cloudSourcesEmpty:
          "Supports Baidu Netdisk, Guangya Cloud Drive and 115 Cloud · Link them in the console",
        lastRefreshed: "Last refreshed {time}",
        shareMissing: "Local share required",
      },
      smb: {
        test: "Test Connection",
        testOk: "\"{name}\" is reachable",
        edit: "Edit",
        copyUnc: "Copy Network Path",
        openInExplorer: "Open in File Explorer",
        remove: "Remove Share",
        removeConfirmTitle: "Remove \"{name}\"?",
        removeConfirmDesc:
          "Drivemby sources on this share will no longer play on this device, and the saved credential will be deleted from Windows Credential Manager.",
        updateCredential: "Update Credentials",
        authSystem: "Windows Credentials",
        authPassword: "Username & Password",
        authGuest: "Guest",
      },
    },
    drivemby: {
      dialog: {
        titleConnect: "Connect Drivemby",
        titleManage: "Manage Drivemby Connection",
        subtitle:
          "Sign in with your Drivemby email and the \"Player Connection\" password from the console.",
        updatePasswordTitle: "Update Drivemby Connection Password",
      },
      field: {
        server: "Server",
        serverPrimary: "Official Primary",
        serverBackupGroup: "Backup Lines",
        serverCustom: "Custom Address…",
        serverCustomPlaceholder: "https://example.com/emby",
        serverHttpWarning: "Unencrypted connection — credentials may be exposed",
        allowHttpLabel: "Allow LAN HTTP (unencrypted)",
        measure: "Test Speed",
        lineFastest: "Fastest",
        email: "Email",
        emailPlaceholder: "name@example.com",
        password: "Connection Password",
        passwordSaved: "Saved (leave blank to keep)",
        passwordHelp:
          "Find or reset it under \"Player Connection\" in the Drivemby console.",
        showPassword: "Show password",
        hidePassword: "Hide password",
        name: "Display Name",
        namePlaceholder: "Drivemby",
      },
      action: {
        test: "Test Connection",
        connect: "Connect",
        connecting: "Connecting…",
        saveChanges: "Save Changes",
        retryIn: "Retry ({seconds})",
      },
      check: {
        server: "Server reachable",
        serverDetail: "{name} · v{version} · {ms} ms",
        auth: "Account verified",
        views: "Library accessible",
        viewsDetail_other: "Found {count} libraries",
      },
      success: "Connected to Drivemby",
      validation: {
        emailInvalid: "Enter a valid email address",
        passwordRequired: "Enter your connection password",
        urlInvalid: "Address must start with https:// or http://",
      },
    },
    smb: {
      dialog: {
        titleAdd: "Add SMB Share",
        titleEdit: "Edit SMB Share",
        titleBind: "Link Share for Drivemby Source",
        bindBanner:
          "This Drivemby source is stored at {path}. Add this share to play it directly on this device.",
        prefilledFromDrivemby: "From Drivemby",
        addressParsed: "Address recognized",
      },
      section: {
        server: "Server",
        auth: "Authentication",
        shares: "Shares",
      },
      field: {
        host: "Host",
        hostPlaceholder: "nas.local or 192.168.1.10",
        hostHelp: "You can also paste a \\\\host\\share or smb:// address",
        port: "Port",
        portHelpNonDefault:
          "Phase 1 only supports standard SMB TCP port 445.",
        authMode: "Authentication",
        domain: "Domain",
        domainPlaceholder: "WORKGROUP (optional)",
        user: "Username",
        password: "Password",
        passwordSaved: "Saved (leave blank to keep)",
        credentialNote: "Passwords are stored only in Windows Credential Manager.",
        share: "Share",
        sharePlaceholder: "e.g. Movies or Media",
        shareManual: "Enter share name manually",
        rootPath: "Root Path",
        rootPathPlaceholder: "/ (entire share) or /Video",
        rootPathHelp: "Only this folder and its subfolders are authorized",
        rootPathBindHelp:
          "Authorizing the whole share lets other sources on it play too",
        displayName: "Display Name",
        aliases: "Host Aliases (optional, comma-separated)",
        aliasesPlaceholder: "e.g. 192.168.1.10, nas.lan",
      },
      auth: {
        systemHelp:
          "Uses credentials Windows has saved for this host, or your current sign-in.",
        guestHelp:
          "Guest access may be blocked by SMB signing or local security policy.",
      },
      action: {
        listShares: "List Shares",
        browse: "Browse…",
        selectFolder: "Select This Folder",
        test: "Test Connection",
        save: "Save Share",
        saveCount_one: "Add {count} Share",
        saveCount_other: "Add {count} Shares",
        saveAnyway: "Save Anyway",
      },
      shares: {
        loading: "Loading shares…",
        empty: "No accessible shares on this host",
        alreadyAdded: "Added",
      },
      check: {
        resolve: "Resolve host",
        port: "Port reachable",
        auth: "Authentication",
        read: "Share readable",
        seek: "Random access",
        seekSkipped: "Skipped · No video files found",
      },
      success: "Share saved",
      bindSuccess: "Share linked — ready to play",
      validation: {
        hostRequired: "Enter a host",
        portInvalid: "Port must be 1–65535 (Phase 1 supports 445)",
        shareRequired: "Enter a share name",
        userRequired: "Enter a username",
      },
    },
    browse: {
      kind: {
        movies: "Movies",
        tvshows: "TV Shows",
        boxsets: "Collections",
        all: "All",
      },
      searchPlaceholder: "Search {library}",
      sort: {
        label: "Sort",
        sortName: "Title",
        dateCreated: "Date Added",
        premiereDate: "Release Date",
        productionYear: "Year",
        communityRating: "Rating",
        datePlayed: "Recently Played",
        asc: "Ascending",
        desc: "Descending",
        unsupported: "Not supported by this source",
      },
      filter: {
        all: "All",
        unplayed: "Unwatched",
        played: "Watched",
        favorite: "Favorites",
        genre: "Genre",
        genreSelected: "Genre · {first} +{rest}",
        genreSearch: "Search genres",
        filters: "Filters",
        clear: "Clear Filters",
      },
      total_one: "{count} title",
      total_other: "{count} titles",
      collectionBadge: "Collection · {count}",
      collectionMeta_other: "Collection · {count} titles",
      seasonsCount_one: "{count} Season",
      seasonsCount_other: "{count} Seasons",
      breadcrumbCollections: "Collections",
      empty: {
        library: "This library is empty",
        libraryDesc: "Titles appear here once Drivemby finishes organizing.",
        filtered: "No matching titles",
        search: "No results for \"{query}\"",
        clearSearch: "Clear Search",
      },
      error: {
        title: "Couldn't load library",
      },
      quickPlay: "Play",
    },
    detail: {
      play: "Play",
      resume: "Resume",
      resumeRemaining: "Resume · {remaining}",
      resumeAt: "Resume from {time}",
      playEpisode: "Play S{s}E{e}",
      resumeEpisode: "Resume S{s}E{e} · {time}",
      preparing: "Preparing…",
      preparingSlow: "Still preparing…",
      retry: "Retry",
      playFromStart: "Play from Beginning",
      chooseSource: "Choose Source…",
      bindToPlay: "Link Share to Play",
      unaired: "Not Yet Aired",
      watchlistAdd: "Add to Watchlist",
      watchlistRemove: "Remove from Watchlist",
      watchlistAdded: "Added to Watchlist",
      watchlistRemoved: "Removed from Watchlist",
      favoriteAdd: "Favorite",
      favoriteRemove: "Unfavorite",
      favoriteAdded: "Added to Favorites",
      favoriteRemoved: "Removed from Favorites",
      markPlayed: "Mark as Watched",
      markUnplayed: "Mark as Unwatched",
      markPlayedHint: "Clears resume progress",
      markSeriesPlayedConfirm: "Mark all {count} episodes as watched?",
      copyTitle: "Copy Title",
      overviewExpand: "More",
      overviewCollapse: "Less",
      source: {
        switchCount: "Switch ({count})",
        directLink: "Direct",
        smbLinked: "Local Share · {name}",
        pickerTitle: "Choose Source",
        pickerRemember: "Your choice is remembered for this title",
        needsBinding: "Share required",
      },
      mediaInfo: {
        title: "Media Info",
        video: "Video",
        audio: "Audio",
        subtitle: "Subtitles",
      },
      shareMissing: {
        title: "Link a local share to play",
        desc: "This source is stored on SMB share {share}, which hasn't been added on this device yet.",
        bind: "Link Share",
        useOther: "Use Another Source ({count})",
        copyPath: "Copy Path",
      },
      shareLinked: {
        title: "Linked — ready to play",
      },
      shareOffline: {
        title: "Share unavailable",
        desc: "Can't reach {share}. Make sure the NAS is on and on the same network.",
        edit: "Edit Share",
      },
      shareAuthFailed: {
        title: "Share credentials rejected",
        desc: "{share} rejected the saved credentials.",
      },
      sharePathDenied: {
        title: "This source is outside the authorized folder",
        adjust: "Adjust Root Path",
      },
      ticket: {
        label: "ADMIT ONE",
        no: "No. {no}",
      },
      episodes: "Episodes",
      season: "Season {n}",
      specials: "Specials",
      episodeNumber: "Episode {n}",
      episodeRange: "Episodes {a}–{b}",
      episodesSummary: "{count} episodes · {played} watched",
      nowWatching: "Watching",
      upNext: "Up Next",
      airsOn: "Airs {date}",
      seasonEmpty: "No episodes in this season",
      similar: "More Like This",
      error: {
        notFound: "This title is no longer in the library",
        load: "Couldn't load details",
      },
    },
    watch: {
      watching: {
        title: "Watching",
        continue: "Continue Watching",
        nextUp: "Up Next",
        history: "History",
      },
      menu: {
        resume: "Resume",
        playFromStart: "Play from Beginning",
        viewDetails: "View Details",
        markPlayed: "Mark as Watched",
        hideFromResume: "Hide from Continue Watching",
      },
      toast: {
        hidden: "Hidden from Continue Watching",
        markedPlayed: "Marked as watched",
        removedWatchlist: "Removed from Watchlist",
        removedFavorites: "Removed from Favorites",
        synced: "Synced",
        syncFailed: "Couldn't sync with Drivemby — change reverted",
      },
      empty: {
        watching: {
          title: "Nothing in progress",
          desc: "Titles you start appear here and sync across your devices.",
          cta: "Browse Libraries",
        },
      },
      watchlist: {
        title: "Watchlist",
        empty: {
          title: "Your watchlist is empty",
          desc: "Tap Watchlist on any title to save it for later.",
        },
      },
      favorites: {
        title: "Favorites",
        empty: {
          title: "No favorites yet",
          desc: "Favorite the titles you love to find them quickly.",
        },
      },
      sort: {
        dateAdded: "Date Added",
        title: "Title",
        year: "Year",
      },
      filter: {
        all: "All",
        movies: "Movies",
        shows: "TV Shows",
      },
      remove: {
        watchlist: "Remove from Watchlist",
        favorites: "Unfavorite",
      },
      history: {
        title: "Playback History",
        searchPlaceholder: "Search history",
        clear: "Clear History",
        clearTitle: "Clear Playback History",
        clearDesc:
          "Favorites, watchlist, watched status and resume progress are not affected.",
        clearAll: "All history",
        clearBeforeToday: "Before today",
        clearBefore7d: "Older than 7 days",
        clearBefore30d: "Older than 30 days",
        clearConfirm: "Clear",
        cleared: "History cleared",
        deleted: "Entry deleted",
        watchedPercent: "{p}% watched",
        watchedAt: "At {time}",
        completed: "Completed",
        thisDevice: "This Device",
        resume: "Resume",
        empty: {
          title: "No playback history",
          search: "No history matches \"{query}\"",
        },
      },
      calendar: {
        placeholder: "Calendar is coming in a later version",
      },
    },
    home: {
      continueWatching: "Continue Watching",
      latest: "Recently Added",
      sectionError: "This section failed to load",
      onboarding: {
        title: "Connect Drivemby to start your library",
        desc: "Link Baidu Netdisk, Guangya Cloud Drive or 115 Cloud, and Drivemby organizes them into a poster-rich library. Rex handles high-quality playback and progress sync.",
        cta: "Connect Drivemby",
        secondary: "Add Local Share",
        link: "What is Drivemby?",
        smbOnlyNote:
          "Titles on SMB shares appear here after Drivemby organizes them",
        portNotice:
          "Notice: Rex is originally a macOS, iOS, and Apple TV app. This is an independent Windows port with no affiliation to the official Rex app and no intention to impersonate it; it simply connects to the same Drivemby service with a matching workflow.",
        feature1: "Cloud libraries",
        feature1Desc: "Posters, seasons and collections",
        feature2: "Local playback",
        feature2Desc: "Smooth seeking over SMB",
        feature3: "Synced progress",
        feature3Desc: "Resume, watchlist and favorites follow your account",
      },
      libraryEmpty: {
        title: "Your library is being organized",
        desc: "Check progress in the Drivemby console. Titles appear here automatically when ready.",
      },
      placeholderNotice:
        "This view will arrive in an upcoming phase. Connect Drivemby or add a local SMB share under Libraries first.",
    },
    errors: {
      network: "Network error. Check your connection and try again.",
      timeout: "The request timed out. Try again later.",
      tls: "Couldn't establish a secure connection (certificate error).",
      httpsRequired: "HTTPS is required by default. Enable 'Allow LAN HTTP' explicitly for plain HTTP.",
      authInvalid: "Incorrect email or connection password.",
      authExpired: "Your sign-in has expired. Please update your password and sign in again.",
      rateLimited: "Too many requests. Try again in {seconds}s.",
      server: "Server unavailable ({code}).",
      pluginNonPublicDns: "The plugin server resolves to a non-public address. If your proxy uses Fake-IP mode, configure it to return the public IP for this domain.",
      pluginAccessDenied: "The plugin server denied access (HTTP {code}). Check the API authorization or change the server.",
      unknown: "Something went wrong.",
      smbHostUnreachable: "Can't find host {host}.",
      smbPortBlocked: "Port {port} is unreachable. It may be blocked by a firewall.",
      smbAltPortUnsupported: "Phase 1 only supports SMB on TCP port 445.",
      smbAuthFailed: "Incorrect username or password.",
      smbCredentialConflict: "Windows already has an SMB session to this host with different credentials (error 1219).",
      smbGuestDenied: "This host doesn't allow guest access. Use a username and password instead.",
      smbShareNotFound: "Share {share} doesn't exist or access is denied.",
      smbPathNotFound: "Root path not found or outside authorized folder.",
      storageConflict: "Settings were modified by another window. Reloaded latest values; please retry.",
      linkExpired: "Playback link expired. Refreshing…",
      playbackFailed: "Couldn't play this source.",
      noMediaSources: "No playable sources are available for this title.",
    },
    settings: {
      windowTitle: "Rex Settings",
      groups: {
        general: "General",
        playbackExperience: "Playback Experience",
        appPreferences: "App Preferences",
        services: "Services",
        app: "App",
        about: "About",
      },
      items: {
        "rex-pro": { label: "Rex PRO", desc: "Plans, licensing entitlements, and membership benefits." },
        cache: { label: "Cache", desc: "Image cache, playback buffers, downloads, AI models, and library data cleanup." },
        icloud: { label: "iCloud", desc: "Sync toggle, status, manual sync, backup, and restore." },
        trakt: { label: "Trakt", desc: "Trakt connection, authorization status, read and scrobble scopes." },
        playback: {
          label: "Playback",
          desc: "Default volume, hardware decoding, auto-skip intro/credits, and SMB diagnostic fallback.",
        },
        "picture-sound": {
          label: "Picture and Sound",
          desc: "Aspect mode, HDR, SDR-to-HDR, dynamic tone mapping, upscaling, audio engine, Atmos, and preferred languages.",
        },
        controls: {
          label: "Controls",
          desc: "Seek step seconds, double-click fullscreen, playback rates, and 8 recordable shortcuts.",
        },
        "ai-subtitles": {
          label: "AI Subtitles",
          desc: "ASR models, target language, system or AI translation providers, rules, and usage.",
        },
        "aggregated-data": {
          label: "Aggregated Data",
          desc: "Metadata, poster and logo language, provider priority, source sorting, and server thumbnails.",
        },
        modules: {
          label: "Modules",
          desc: "Import RexScript modules by file or URL, manage sources, toggles, ordering, and capabilities.",
        },
        interface: {
          label: "Interface",
          desc: "Theme mode, display language, and multi-window synced settings.",
        },
        "episode-reminders": {
          label: "Episode Reminders",
          desc: "Default reminder schedule, notifications, and library arrival alerts.",
        },
        "reverse-proxy": {
          label: "Reverse Proxy",
          desc: "Configure proxy endpoints and bind them to media server routes.",
        },
        "self-hosted-subscriptions": {
          label: "Self-hosted Service Subscriptions",
          desc: "Toggle, endpoint URL, credentials or API token, OTP test, and verification state.",
        },
        "pro-licensing": {
          label: "PRO and Licensing",
          desc: "Account profile, active devices, benefits, and orders.",
        },
        feedback: {
          label: "Feedback and Improvements",
          desc: "Submit bug reports, attach logs, and review feedback sessions.",
        },
        onboarding: {
          label: "Onboarding",
          desc: "Re-enter the first-run onboarding guide.",
        },
        about: {
          label: "About Rex",
          desc: "Application version, privacy policy, terms, and TMDB attribution.",
        },
      },
      interfacePreview: {
        themeLabel: "Appearance",
        languageLabel: "Language",
        sidebarLabel: "Main Window Sidebar Mode",
        sidebarExpanded: "Expanded (248px)",
        sidebarCompact: "Compact (64px)",
        placeholderBadge: "Phase 1 · Synced Settings",
        syncedBadge: "Synced with SQLite",
        defaultVolumeLabel: "Default Volume",
        hwdecLabel: "Hardware Decoding",
        autoSkipIntroLabel: "Auto-skip Intro",
        autoSkipCreditsLabel: "Auto-skip Credits",
        diagnosticSection: "Advanced / Diagnostics",
        smbDirectUncLabel: "SMB Direct UNC Fallback (Diagnostic)",
        smbDirectUncDesc:
          "Disabled by default (uses 127.0.0.1 loopback Range proxy). Enable only for SMB diagnostics.",
        saving: "Saving…",
        saved: "Saved",
        conflictReloaded: "Updated from another window — latest settings loaded",
      },
    },
    player: {
      ...phase5En,
      labels: phase5Additional("en"),
      backToMain: "Main Window",
      defaultTitle: "Rex Player",
      phaseLabel: "Phase",
      generationLabel: "Gen",
      loadPlaceholder: "Enter local video path (e.g. D:\\Videos\\demo.mkv) or test URL…",
      loadButton: "Open Local / URL",
      loadDemoButton: "Load Demo Spec",
      play: "Play",
      pause: "Pause",
      fullscreen: "Fullscreen",
      exitFullscreen: "Exit Fullscreen",
      toggleHud: "Spec HUD",
      alwaysOnTop: "Pin on Top",
      close: "Close Player",
      transparentHint: "Win32 libmpv surface underneath · Overlay uses 0.88 tinted glass",
      hudTitle: "Startup Spec HUD",
      hudEmpty: "No media loaded",
      volume: "Volume",
      seekBack: "Back 10s",
      seekForward: "Forward 10s",
      preparing: "Preparing playback…",
      buffering: "Buffering…",
      errorTitle: "Playback stopped",
      errorSwitchSource: "Try Another Source",
      errorBindInMain: "Link in Main Window",
      nextEpisode: "Next Episode",
      transportHttp: "HTTP Direct",
      transportSmbProxy: "SMB Proxy",
      transportSmbUnc: "SMB UNC Direct",
      transportLocal: "Local File",
    },
  },
};
