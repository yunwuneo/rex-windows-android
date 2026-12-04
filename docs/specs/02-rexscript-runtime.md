# RexScript Windows 兼容规格

目标版本为 **Rex 1.0.2（Build 19，macOS arm64）**，脚本引擎兼容版本为 **`0.0.6`**。四个随包模块都是可移植的普通 JavaScript。Windows 端可以采用 **Tauri 2 + Rust + rquickjs**，由 Rust 提供网络、TMDB、存储和播放器适配，由独立 JS 上下文保留全局入口、同步桥和 Promise 行为。

本规格以随包 JS、嵌入桥和 Mach-O 静态证据为依据。已在 Node `vm` 中使用原样脚本、原样桥和模拟宿主通过 8 项离线检查。原应用、真实插件服务和 Windows 运行时均未参与测试。项目文件未修改。当前会话未提供 REA 原生工具，本次复用了已保存的 REA JavaScript Evidence，并用本机只读工具补核 Mach-O。目标二进制 SHA-256 为 `742aa89ba74d0bee9a82eff3da10b38322bacb84ed3badb6cffed4e369063b41`。下文标为「移植约定」的行为是 Windows 实现决策。  
[目标二进制](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex) · [原生反汇编](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:44) · [REA 摘要与父证据 ID](/Users/neo/TestReverse/rex/analysis/evidence/official-modules.summary.json) · [REA 完整记录](/Users/neo/TestReverse/rex/analysis/evidence/official-modules.rea.json)

## 1. 元数据、安装与参数

### 1.1 脚本加载

1. 为脚本创建独立 JS 全局上下文，安装原生桥和内嵌 JS。
2. 按 **classic Script** 求值源代码。四个官方包均使用顶层 `WidgetMetadata = {...}` 和全局 `function` 声明。保留原脚本的严格模式语义，宿主避免自行包裹成 ESM 或强制加 `"use strict"`。
3. 从全局读取 `WidgetMetadata`，序列化后解析为宿主清单。以 `functionName` 查找全局可调用函数。`module` 和 `exports` 是预声明对象，桥代码明确保留全局入口语义。
4. 在安装或加载时检查 `requiredVersion`。随包脚本的要求为 `0.0.1` 或 `0.0.2`。原版对缺段、预发行标记及非法版本字符串的比较行为尚未确认。**移植约定**可对合法三段数字做数值比较，并明确报告非法版本。
5. 入口可返回普通值或 Promise。原生运行时保留回调、待处理调用和异常信息。序列化辅助函数将 `null`、`undefined` 转为 `null`，原样返回字符串，并用 `JSON.stringify` 序列化其他值。入口返回字符串时，后续解码仍取决于功能的目标类型。  
[开发指引](/Users/neo/TestReverse/rex/analysis/03-module-development.md:5) · [嵌入桥](/Users/neo/TestReverse/rex/analysis/evidence/embedded-js-bridges.txt:1) · [原生字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [Mach-O，序列化脚本 `0x1033bb460`、全局注入 `0x102343cb8`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

### 1.2 `WidgetMetadata` 线格式

下表中的类型来自官方 JS、`ScriptManifest` 的 Swift typeref 和 `CodingKeys`。Swift 模型中非 Optional 的属性可能在解码时补默认值，线格式的省略规则以官方正例为准。

| 字段 | 类型及含义 |
|---|---|
| `id` | `string`，脚本稳定标识，例如 `rex.tmdb` |
| `title` | `string`，脚本名称 |
| `version` | `string`，脚本发布版本 |
| `requiredVersion` | `string`，最低脚本引擎版本 |
| `description`、`author`、`site` | 可省略的 `string` |
| `iconurl` / `iconUrl` / `iconURL` | 可省略的 `string`，原生键表含三种拼写。随包脚本使用 `iconurl` |
| `globalParams` | 可省略的 `ParamItem[]`，同一脚本各入口共享的参数声明 |
| `modules` | `Module[]`，声明列表入口和功能入口 |
| `search` | 可省略的 `Module` 形状单对象。`nlsearch.js` 的 `search` 省略 `id`、`type` 和 `cacheDuration` |
| `detailCacheDuration` | 可省略的 `number`，Swift 存为 `Double`，供详情缓存使用 |
| `i18n` | 可省略的 `Record<语言标识, Record<原文, 译文>>` |

`Module` 线字段为 `id: string`、`title: string`、`functionName: string`，另有 `subtitle?: string`、`type?: string`、`params?: ParamItem[]`、`cacheDuration?: number`、三种图标键。`modules[]` 的官方项均含 `id`，顶层 `search` 可以省略。普通列表项通常省略 `type`。`cacheDuration` 以秒配置，官方 AI 发现项填 `3600`。省略 TTL 时原版各入口的默认值待测。  
[开发指引](/Users/neo/TestReverse/rex/analysis/03-module-development.md:54) · [原生字段，`ScriptManifest` 从 `0x10327cb64` 起](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [AI 搜索声明](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/nlsearch.js:160)

### 1.3 参数声明及注入

```ts
type ParamType =
  | "input" | "count" | "page" | "offset" | "constant"
  | "enumeration" | "language" | "timezone" | "folder"
  | "userId" | "configId"

type Option = { title: string; value: string }
type BelongTo = { paramName: string; value: string[] }

interface ParamItem {
  name: string
  title: string
  type: ParamType
  value?: string
  description?: string
  placeholders?: Option[]
  enumOptions?: Option[]
  belongTo?: BelongTo
  startPage?: number // 整数
}
```

- 原生 `ParamItem`、选项、占位项及依赖项均有内部 `id`，各自的 JSON `CodingKeys` 没有 `id`。`belongTo` 的官方线格式是单对象，`value` 是字符串数组，原生内部归一化为依赖项数组。单对象是已证实的输入，线格式的多依赖数组仍需验证。
- 普通对象型调用的原生参数类型为 `[String:String]`。应把页码、数量、季集和 ID 当作字符串注入，并保留前导零与复合 ID。`startPage` 是声明中的整数，和传入 JS 的页码值类型不同。各调用使用独立参数对象，官方 TMDB 方法会删除或改写其中的键。
- `input`、`enumeration`、`constant` 分别用于输入、选项和固定值。`page`、`offset`、`count` 来自浏览调度。`language`、`timezone`、`userId`、`configId` 有原生环境字段支持。`folder` 的实际路径表示及 `page`、`offset`、`count` 的缺省数值仍待原版探针确认。
- 用户填写的全局值在宿主侧保存。原生有 `ScriptGlobalParameterSettings` 和 `ParamAssembly.Environment.storedGlobalValue: (String) -> String?`，调用时根据参数名读取，并装配到单个参数对象。`apiKey` 可以是 `input` 的普通参数名。四个官方包及桥分发中均无独立 `Widget.apiKey` 或全局 `apiKey`。`userId` 类型则确实由宿主环境提供。
- **移植约定**按已安装脚本身份和参数名保存全局值，按配置身份保存入口值。优先使用显式设置，然后补声明默认值，并让分页、播放上下文和身份字段由对应宿主调用生成。原版同名键冲突顺序、全局参数数据库键名和迁移政策仍待确认。对有凭据含义的参数可用 Windows 凭据存储，日志、缓存键和配置导出应只保留必要的非明文信息。  
[参数声明证据](/Users/neo/TestReverse/rex/analysis/03-module-development.md:82) · [原生 `ParamAssembly`、`ScriptInvocationArguments` 和设置模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [官方 `belongTo` 用例](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/rex-tmdb.js:764)

### 1.4 导入、更新和缓存

| 来源 | 兼容行为 |
|---|---|
| 单 JS URL | 下载脚本，解析并验证 `WidgetMetadata`，建立 `remote` 模块记录。保留来源 URL、独立安装记录 ID 和脚本 `widgetID` |
| 模块源 JSON URL | 根对象为 `{title?:string, description?:string, icon?:string, widgets:Entry[]}`。`Entry` 原生字段为 `id,title,description,requiredVersion,version,author,url`，类型均为字符串，另有可省略的 `i18n`，类型与脚本一致。`url` 指向可下载脚本 |
| 本地文件 | 通过添加文件导入 `.js`，建立 `local` 记录，保留原文件名。原生有 `imported-scripts-staging`、`imported-scripts`，以及 `Promotion {destination, backup}` |
| 官方随包模块 | 以随包 `manifest.json` 及四份本地脚本为起点。清单同时记录各脚本的远端 URL，供来源识别和更新使用 |
| 首页配置 | 布局文档通过模块及列表方法构成首页。该文档依赖安装后的模块身份与方法 ID |

缓存至少有四组独立生命周期：

- **下载与引擎缓存。** `ScriptEngineHub` 持有下载缓存目录、运行实例、加载任务、缓存代次和来源别名。模块记录含 `sourceID`、`widgetID`、`version`、`requiredVersion`、`isDisabled`、`location`、`originalFileName` 等。来源记录含 `lastRefreshAt`。存在手动刷新、模块安装失败、来源已变化及重复导入处理。
- **首页列表结果。** 原生 `ScriptShelfResultCache` 有内存、磁盘目录、进行中任务、代次和键修订，快照含 `payload`、`items`、`storedAt`、`cacheDuration`。
- **详情及播放。** 详情缓存模型的键含 `cardID`、`link`、`moduleURL`，存在 `detailCacheDuration`、独立播放资源缓存和弹幕阶段缓存。官方弹幕脚本注释提到空弹幕在 App 侧不写缓存，可用作补测线索。
- **脚本存储。** `Widget.storage` 和 `Widget.sharedCache` 有独立桥。共享缓存无自动过期，设置中的模块缓存清理会删除共享缓存。普通存储具有独立脚本存储身份与历史身份字段。

**移植约定**先暂存下载内容，验证元数据、入口和版本，再原子替换安装记录及脚本。更新后使旧 VM 和该版本的结果缓存失效，沿用稳定安装身份下的用户设置。列表缓存键至少覆盖模块身份、脚本修订、方法、参数和会影响结果的环境。网络下载的 ETag、定期刷新间隔、同版本覆盖、降级和各类默认 TTL，目前证据不足以复刻原版。  
[随包 manifest](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/manifest.json) · [模块源开发指引](/Users/neo/TestReverse/rex/analysis/03-module-development.md:270) · [原生安装和缓存模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [Mach-O，`imported-scripts` `0x10335d150`、`script-shelf-cache` `0x10336dd80`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

加密格式属于安装前处理。该版本识别 `REXENC`，拒绝 `FWENC`。已见信封字段 `v,mkv,alg,iv,kb,body`，`alg` 校验为 `A256GCM`。官方内容密钥依赖 Rex 后端签发的 key session 及设备侧密钥存储。四个随包脚本均可直接以明文加载。Windows 如要支持加密模块，需要能获得授权的密钥服务和对应的安装适配。  
[原生加密格式](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:74)

## 2. 功能入口与返回值

| 功能 | 发现和调用 | JS 返回 |
|---|---|---|
| 首页、分类、榜单 | 普通 `modules[]` 项，调用 `global[functionName](params)`。分类通常由枚举参数实现 | `MediaItem[]`。末页和空列表用 `[]` |
| 搜索 | 优先支持顶层 `WidgetMetadata.search` 声明，调用指定全局入口。原生同时识别功能分类 `search`。官方 AI 搜索证明了 `keyword`，脚本还接受 `query` | `MediaItem[]`。单独只有 `modules[].type:"search"` 时的优先级、关键词别名注入待测 |
| 详情 | 存在全局 `loadDetail`。引擎具有字符串 `link` 和对象 `parameters` 两种入参表示。播放详情 Provider 确认检查 `loadDetail`。Windows 应保留两种调用能力，按具体路由选择 ABI | `MediaItem`，可含 `childItems`、`episodeItems`、`relatedItems`、`videoUrl`、`externalSubtitles`。各详情分支接受单对象或数组的矩阵仍待测 |
| 播放资源 `stream` | 匹配 `modules[].type == "stream"`、`id == "loadResource"` 或 `functionName == "loadResource"`。按声明调用方法，兼容 `loadResource(params)`。实参可含 `link,season,episode,seriesName` 及环境值，原生路径还见 `user`、`conf` | 单对象或数组。原生尝试解码 `StreamSource` 或带播放字段的 `MediaItem`，然后映射成播放资源 |
| 字幕 `subtitle` | `loadSubtitle(params)`。实际装配中有 `type,tmdbId,season,episode,title`，还观察到 `seriesName` 补入路径 | `SubtitleCandidate[]`。原生调用点绑定的解码目标就是该数组 |
| 字幕归档 | `resolveSubtitleArchive(params)`，可选入口。字段 `title,type,tmdbId,season,episode,archiveName,subtitleLanguage,files`。**`files` 是 JSON 字符串**，解码后为 `{path:string,name:string,fileExtension:string,size?:integer}[]` | `{fileName:string}`。宿主从归档候选中取所选文件，原生还有体积和路径检查 |
| 弹幕 `danmu` | 按固定方法 ID `searchDanmu`、`getDetail`、`getComments` 找声明，再用其 `functionName`。四个官方入口样例中弹幕脚本的对应名称为 `searchDanmu`、`getDetailById`、`getCommentsById` | 顺序为 `{animes:[…]}`、分集数组、`{comments:[…]}`。官方无 `commentId` 时返回 `null` |
| 订阅钩子 `mediaHook` | 分类和调试裸调用存在。Build 19 随包设置文案明确说明尚无生产消费链路 | 调试调用结果由调试器展示，原版未定义生产回调或返回 Schema |

弹幕的上下文键为 `tmdbId,type,title,seriesName,episodeName,airDate,runtime,premiereDate,season,episode,link,videoUrl,commentId,animeId`，外加声明的全局 `server`。`type` 为 `movie`、`tv`。宿主应原样传递番剧候选 ID 到详情阶段，再把分集 ID 作为 `commentId` 传入弹幕阶段。以数字解析或删除前缀会丢失来源身份。  
[原生入口和证据地址](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:66) · [弹幕声明及参数注释](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:1) · [mediaHook 随包文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/AppSettings.strings:99) · [Mach-O，字幕数组 `0x10074e6fc`、归档 JSON `0x10074ba20`、`fileName` `0x1007532d8`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

### 2.1 返回 JSON Schema

以下 Draft 2020-12 `$defs` 可用作 Windows 解码器和测试夹具。`required` 表示保守的有效载荷要求。根对象按入口引用对应 `$defs`。保留额外字段，允许分阶段归一化原版别名及 Swift 内部默认值。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "Id": { "type": ["string", "integer"] },
    "Headers": {
      "type": "object",
      "additionalProperties": { "type": "string" }
    },
    "MediaSubtitle": {
      "type": "object",
      "required": ["url"],
      "properties": {
        "url": { "type": "string" },
        "name": { "type": "string" },
        "language": { "type": ["string", "null"] },
        "headers": { "$ref": "#/$defs/Headers" },
        "isDefault": { "type": "boolean" }
      }
    },
    "NamedId": {
      "type": "object",
      "required": ["id", "title"],
      "properties": {
        "id": { "$ref": "#/$defs/Id" },
        "title": { "type": "string" }
      }
    },
    "Person": {
      "type": "object",
      "required": ["title"],
      "properties": {
        "id": { "$ref": "#/$defs/Id" },
        "title": { "type": "string" },
        "avatar": { "type": ["string", "null"] },
        "role": { "type": ["string", "null"] }
      }
    },
    "Trailer": {
      "type": "object",
      "required": ["videoUrl"],
      "properties": {
        "videoUrl": { "type": "string" },
        "coverUrl": { "type": ["string", "null"] }
      }
    },
    "MediaItem": {
      "type": "object",
      "required": ["id", "type"],
      "properties": {
        "id": { "$ref": "#/$defs/Id" },
        "type": { "type": "string" },
        "title": { "type": ["string", "null"] },
        "description": { "type": ["string", "null"] },
        "coverUrl": { "type": ["string", "null"] },
        "coverRatio": { "type": ["number", "null"] },
        "posterPath": { "type": ["string", "null"] },
        "detailPoster": { "type": ["string", "null"] },
        "backdropPath": { "type": ["string", "null"] },
        "backdropPaths": { "type": "array", "items": { "type": "string" } },
        "releaseDate": { "type": ["string", "null"] },
        "mediaType": { "type": ["string", "null"] },
        "rating": { "type": ["number", "null"] },
        "genreTitle": { "type": ["string", "null"] },
        "genreItems": { "type": "array", "items": { "$ref": "#/$defs/NamedId" } },
        "peoples": { "type": "array", "items": { "$ref": "#/$defs/Person" } },
        "customHeaders": { "$ref": "#/$defs/Headers" },
        "language": { "type": ["string", "null"] },
        "duration": { "type": ["number", "null"] },
        "durationText": { "type": ["string", "null"] },
        "trailers": { "type": "array", "items": { "$ref": "#/$defs/Trailer" } },
        "trailerUrls": { "type": "array", "items": { "type": "string" } },
        "previewUrl": { "type": ["string", "null"] },
        "videoUrl": { "type": ["string", "null"] },
        "link": { "type": ["string", "null"] },
        "season": { "type": ["integer", "null"] },
        "episode": { "type": ["integer", "null"] },
        "playerType": { "type": ["string", "null"] },
        "externalSubtitles": { "type": "array", "items": { "$ref": "#/$defs/MediaSubtitle" } },
        "childItems": { "$ref": "#/$defs/MediaList" },
        "episodeItems": { "$ref": "#/$defs/MediaList" },
        "relatedItems": { "$ref": "#/$defs/MediaList" }
      }
    },
    "MediaList": { "type": "array", "items": { "$ref": "#/$defs/MediaItem" } },
    "StreamSource": {
      "type": "object",
      "required": ["name", "url"],
      "properties": {
        "name": { "type": "string" },
        "url": { "type": "string" },
        "sourceDescription": { "type": ["string", "null"] },
        "customHeaders": { "$ref": "#/$defs/Headers" },
        "headers": { "$ref": "#/$defs/Headers" },
        "playerType": { "type": ["string", "null"] }
      }
    },
    "StreamEntry": {
      "anyOf": [{ "$ref": "#/$defs/StreamSource" }, { "$ref": "#/$defs/MediaItem" }]
    },
    "StreamResult": {
      "anyOf": [
        { "$ref": "#/$defs/StreamEntry" },
        { "type": "array", "items": { "$ref": "#/$defs/StreamEntry" } }
      ]
    },
    "SubtitleCandidate": {
      "type": "object",
      "required": ["url"],
      "properties": {
        "id": { "$ref": "#/$defs/Id" },
        "url": { "type": "string" },
        "lang": { "type": ["string", "null"] },
        "title": { "type": ["string", "null"] },
        "headers": { "$ref": "#/$defs/Headers" },
        "customHeaders": { "$ref": "#/$defs/Headers" },
        "behaviorHints": {
          "type": "object",
          "properties": {
            "proxyHeaders": {
              "type": "object",
              "properties": { "request": { "$ref": "#/$defs/Headers" } }
            }
          }
        },
        "archivePaths": { "type": "array", "items": { "type": "string" } },
        "files": { "type": "array" }
      }
    },
    "SubtitleResult": { "type": "array", "items": { "$ref": "#/$defs/SubtitleCandidate" } },
    "ArchiveSelection": {
      "type": "object",
      "required": ["fileName"],
      "properties": { "fileName": { "type": "string" } }
    },
    "DanmuEpisode": {
      "type": "object",
      "required": ["episodeId", "episodeTitle"],
      "properties": {
        "episodeId": { "$ref": "#/$defs/Id" },
        "episodeTitle": { "type": "string" },
        "episodeNumber": { "$ref": "#/$defs/Id" }
      }
    },
    "DanmuDetail": { "type": "array", "items": { "$ref": "#/$defs/DanmuEpisode" } },
    "DanmuSearch": {
      "type": "object",
      "required": ["animes"],
      "properties": {
        "animes": {
          "type": "array",
          "items": {
            "type": "object",
            "required": ["animeId", "animeTitle"],
            "properties": {
              "animeId": { "$ref": "#/$defs/Id" },
              "bangumiId": { "$ref": "#/$defs/Id" },
              "animeTitle": { "type": "string" },
              "type": { "type": "string" },
              "episodes": { "$ref": "#/$defs/DanmuDetail" }
            }
          }
        }
      }
    },
    "DanmuComments": {
      "type": ["object", "null"],
      "required": ["comments"],
      "properties": {
        "comments": {
          "type": "array",
          "items": {
            "type": "object",
            "required": ["p", "m"],
            "properties": { "p": { "type": "string" }, "m": { "type": "string" } }
          }
        }
      }
    }
  }
}
```

解码时还有以下兼容点：

- `MediaItem.id` 原生归一化为字符串，官方既返回数字 ID，也返回 `movie.603`、`tv.603` 等复合 ID。`type:"tmdb"` 决定条目身份解析，`mediaType:"movie"|"tv"` 决定媒体类型。两者应独立保留。
- `MediaItem.CodingKeys` 涵盖 `name`、`posterUrl/posterURL/posterurl/poster_url`、`detailPosterPath/detailPosterUrl/detailPosterURL/detail_poster/detail_poster_path`、`backdropImageUrls`、`media_type`、`genres/categories`、`people/actors/cast`、`trailerItems/trailerUrl/remoteTrailers`、`seasonIndex/seasonNumber`、`headers`、`subtitleTracks/subtitles` 及头像和角色别名。各别名同时出现时的优先顺序待测。
- `StreamSource` 线格式使用 `sourceDescription`。映射至 App 层播放资源后字段名为 `description`，该层还有 `subtitles`。`loadSubtitle` 的候选线格式使用 `lang`，归一化模型字段为 `language`。字幕候选的附加归档线索键包含 `path,relativePath,filePath,archivePath,archiveFilePath`。这些键和内部 `FileHint.paths` 已确认，所有混合输入形式及合并优先级仍待测。
- 弹幕原生 wire comment 对应 `{p,m}`。`p` 的文本内容应交给弹幕解析器，`m` 是显示文本，宿主无需在 JS 桥层改写。番剧和分集在原生模型里以字符串 ID 保存。  
[原生 `MediaItem`、`StreamSource`、字幕与弹幕字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [媒体字段和资源映射](/Users/neo/TestReverse/rex/analysis/03-module-development.md:130) · [Mach-O，字幕 `CodingKeys` `0x10322f2f4`、弹幕键 `0x103367a30`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

## 3. JS 全局、桥接和网络

### 3.1 已恢复的全局和内嵌脚本

| 地址 | 全局及逻辑 |
|---|---|
| `0x1033bb460`、`0x1033bb510` | 原生保存的序列化函数和 `typeof value === "function"` 判断 |
| `0x1033bb640` | 日志对象转字符串用 `JSON.stringify(value,null,2)`，失败回退 `"[Object]"` |
| `0x1033bb8aa` 至 `0x1033bb8d2` | 通过 `JSContext` 注入 `callSwiftSync`、`callSwiftAsync`、`_nativeLog`、`_loadCheerio` |
| `0x1033bb8e0` | 建立 `module = {exports:{}}`、`exports = module.exports`、`Widget = {}`，实现 `Widget.callSync`、`Widget.callAsync` 和 `Widget.i18n` |
| `0x1033bbd90` | 单独注入 `console.log/info/debug/warn/error(...args)`，转发 `_nativeLog(level,args)`。`log`、`info` 都映射到 `info` |
| `0x1033bc000` | `Widget.storage` 和 `Widget.sharedCache` 的同步方法 |
| `0x1033bc740` | `Widget.http.get/post/put/delete/request` |
| `0x1033bd180` | `Widget.tmdb.get` |
| `0x1033bd2e0` | `Widget.html.load(html)` 先同步调用 `_loadCheerio()`，再返回 `cheerio.load(html)` |

`embedded-js-bridges.txt` 收录表中五段 `Widget` 脚本。单独的 console、序列化和函数检测由主二进制补证。Cheerio 是随包独立 IIFE，执行后创建全局 `cheerio`，可用导出为 `load`、`contains`、`merge`。TMDB 片单需要可调用的 `$`、CSS 选择、迭代选中元素及 `.attr()`。随包 Cheerio 已在没有 DOM 的离线环境通过此用例。  
[桥接脚本正文](/Users/neo/TestReverse/rex/analysis/evidence/embedded-js-bridges.txt) · [随包 Cheerio](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/cheerio.bundle.js) · [Mach-O，`JSContext` 注入 `0x102343cb8–0x102343fdc`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

### 3.2 `Widget.*` 完整已证实表面

| 接口 | 参数、返回及失败 |
|---|---|
| `Widget.callSync(methodName, params?)` | 同步调用 `callSwiftSync(methodName, params || {})`，返回原生值。分发族为 `storage.*`、`sharedCache.*`、`i18n`、`ping`。`ping` 返回 `"pong"` |
| `Widget.callAsync(methodName, params?)` | `callSwiftAsync(methodName, params || {}, callback)`。回调值若为字符串则尝试 `JSON.parse`，解析失败保留原字符串。结果具有真值 `error` 时，以 `new Error(decoded.error)` 拒绝 Promise |
| `Widget.i18n(value)` | 非字符串原样返回。字符串同步调用 `i18n`，参数 `{value}`。原生结果为字符串时采用该结果，否则回退原文。使用当前脚本的 `WidgetMetadata.i18n`，原版语言回退顺序仍待测 |
| `Widget.storage.get(key)` | 调用 `storage.getItem`，传 `{key}`，原样返回。缺键的 `null` / `undefined` 边界待测 |
| `Widget.storage.set(key,value)` / `.remove(key)` / `.clear()` | 调用 `storage.setItem({key,value})`、`storage.removeItem({key})`、`storage.clear({})`。包装器返回 `undefined` |
| `Widget.storage.keys()` | 调用 `storage.keys({})`，返回原值或 `[]` |
| `Widget.sharedCache.get(namespace,key)` / `.set(namespace,key,value)` / `.remove(namespace,key)` / `.keys(namespace)` | 分别调用 `sharedCache.getItem/setItem/removeItem/keys`，参数含显式 `namespace`。`keys` 回退 `[]`，写删包装器返回 `undefined`。跨脚本共享，无自动过期，设置的模块缓存清理会删除 |
| `Widget.tmdb.get(api,options?)` | 异步 `tmdb`，传 `{api, params: options.params || {}}`。`api` 如 `"discover/movie"`。解析结果直接包含 `results` 等 TMDB 字段。未配置时存在 `TMDB 桥未配置` 错误 |
| `Widget.html.load(html)` | 同步返回 Cheerio 的可调用选择函数。桥层直接传播加载或解析异常 |
| `Widget.http.*` | 见下一节 |
| 原生异步 `player` | 分发存在，无独立 `Widget.player` 包装，四个官方模块零调用。播放器操作参数和返回值尚无可验收合同，移植时应在明确的播放适配器上实现 |

`storage` 桥的历史注释写着 UserDefaults，当前二进制还含 `ScriptStorageStore`、本地及共享注册表和 `widgetStoreCache`。兼容的可观察行为是同步读写、按脚本身份隔离普通存储、按显式命名空间共享缓存。值的最大尺寸、精确可存类型及清空行为需进一步实测。Windows 基线支持 JSON 值即可覆盖已见桥使用方式。  
[同步桥与缓存注释](/Users/neo/TestReverse/rex/analysis/evidence/embedded-js-bridges.txt:40) · [原生分发 `0x10235b830`、`0x10235c514`](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:48)

### 3.3 `Widget.http` 线合同

```ts
type HttpOptions = {
  headers?: Record<string, string>
  params?: Record<string, unknown>
  allow_redirects?: boolean
  decodable?: boolean
  base64Data?: boolean
  zlibMode?: boolean
}

type HttpRequest = HttpOptions & {
  url: string
  method?: string
  data?: unknown
  timeout?: number
}

type HttpResponse = {
  statusCode?: number
  headers?: Record<string, string>
  data?: unknown
  error?: string
}
```

| 方法 | 桥实际转发 |
|---|---|
| `get(url,options?)` | `url,method:"GET",headers,allow_redirects,params,zlibMode,decodable,base64Data` |
| `post(url,data,options?)` | 和 GET 相同的选项，方法为 `"POST"`，另有 `data` |
| `put(url,data,options?)` | `url,method:"PUT",headers,allow_redirects,params,data,decodable,base64Data` |
| `delete(url,options?)` | `url,method:"DELETE",headers,allow_redirects,params,decodable,base64Data` |
| `request(options)` | 直接将对象交给原生 `request`，可使用 `timeout`，可将 `decodable` 显式设为 `false` |

具体兼容规则：

- **默认值。** 四个便捷方法均写 `options.decodable || true`，因此传 `false` 仍得到 `true`。`base64Data` 默认 `false`。仅 GET 和 POST 包装器转发 `zlibMode`。原生通用请求默认 `GET`、跟随跳转并尝试解码 JSON。`timeout` 以秒计，缺省 **20**，原生钳位 **3–40**。这四个便捷方法均丢弃 `timeout`。
- **原生传输。** HTTP(S) 地址进入 `URLRequest`。`params` 转入 query，`headers` 按字符串键值写入请求头，保留 `Referer`、`User-Agent`、`Content-Type` 等官方脚本依赖的字段。已见 `POST`、`PUT`、`PATCH` 请求体，原生存在 JSON 序列化和表单编码分支。数组、嵌套 query 以及各种 body 类型的编码边界仍需补测。跟随和拒绝重定向分别有原生会话路径。原版还有域名、模块和来源拦截规则，以及宿主自用鉴权头的隔离。
- **Cookie。** 便捷包装器及原生请求计划均无 `cookies` 选项。显式 Cookie 从 `headers.Cookie` 进入一般请求头路径。Mach-O 还确认该 HTTP 客户端以 `defaultSessionConfiguration` 建立会话，GET 合并请求的标识计算读取 `sharedHTTPCookieStorage.cookiesForURL`，这是 Cookie 状态参与去重的证据。原版存储范围、跨模块共享边界，以及显式 `Cookie` 与 jar 的合并优先级待测。Windows 应实现 URL 域和路径匹配的 cookie jar，并使不同 Cookie 状态的请求拥有不同合并键。
- **响应。** 原生模型区分 `statusCode,headers,body,failure,transportErrorCode`，组装 JS 回调对象时见 `statusCode,headers,error,data`。JSON 服务走 `response.data`，HTML 用字符串 `response.data`。`base64Data:true` 可得到 base64 字符串。原生还有 `zlibMode` 解压分支及 UTF-8 失败后的 GB18030 回退。未见 `responseType` 或类似浏览器 `Response` 的 `.json()`、`.text()`、`.arrayBuffer()` 合同。即使把 `responseType` 放进通用 `request`，已恢复的原生计划也没有该字段。
- **失败。** 默认原生网络路径为非 2xx 构造 `HTTP <status>: …`，出现 `failure` 时组装为 `error`，最终在 JS 转为拒绝。随包弹幕兼容桥也可能返回含 `statusCode` 的已兑现响应，因此先处理 Promise 拒绝，再验证状态和业务负载。超时、非法 URL、重定向拒绝及自定义 transport 的错误细节仍需原版对照。  
[HTTP 包装器](/Users/neo/TestReverse/rex/analysis/evidence/embedded-js-bridges.txt:93) · [原生 HTTP 静态分析](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:60) · [Mach-O，超时 `0x1023326ec–0x102332778`、Cookie `0x102332b88` 和 `0x1023337d8`、请求头 `0x10233732c`、状态错误 `0x1023378a8`、GB18030 `0x102337e80`](/Users/neo/TestReverse/rex/Rex.app/Contents/MacOS/Rex)

### 3.4 Web 全局兼容边界

- 可依赖标准 ECMAScript，包括随包使用的 async/await、Promise、Map、Set、`Date`、可选链、空值合并、展开、正则和 URI 编解码。`console` 由宿主注入。
- `danmu.js` 确实尝试 `new URL(server).host`，但在 `try/catch` 内，失败时使用完整服务器字符串作来源标题。Cheerio 也先检查 `typeof URL !== "undefined"`。未在此构建的全局注入中找到 `URL` polyfill。严格兼容模式应允许 `URL` 缺失，测试两条分支，因为标题可能进入绑定 ID。
- 嵌入脚本和已复核注入路径中未找到 `URLSearchParams`、`DOMParser`、`window`、`document`、`fetch`、`XMLHttpRequest`、`atob/btoa`、`TextEncoder/TextDecoder`、`Crypto`、`crypto.subtle` 的注入。不能将这些列为 Rex ABI。原生 AES-GCM 和 HTTP 的 base64 转换各自属于宿主功能。
- `danmu.js` 明确按无 `setTimeout` 的环境设计，注释说明不能轮询 `taskcomment`。也未恢复 `setInterval` 或 Node 的 `require`、`process`、`Buffer` 兼容层。  
[弹幕 URL 回退](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:155) · [弹幕计时器说明](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:843) · [Cheerio 的 URL 条件分支](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/cheerio.bundle.js:2184)

## 4. 官方模块与验收基准

四份脚本均声明 `author:"Rex"`、`site:"https://rexnow.tv"`、同一 `iconurl`，以及 `en,zh-Hant,ja,ko,es,fr,pt-BR,ru,ar` 九组翻译。

| 文件 | `id` | `version / requiredVersion` | 方法 |
|---|---|---|---|
| `rex-tmdb.js` | `rex.tmdb` | `1.2.4 / 0.0.1` | 12 个列表入口 |
| `bangumi.js` | `rex.bangumi` | `1.0.1 / 0.0.1` | 5 个列表入口 |
| `danmu.js` | `rex.danmu` | `1.0.2 / 0.0.2` | 3 个弹幕入口 |
| `nlsearch.js` | `rex.nlsearch` | `1.0.1 / 0.0.1` | 首页 `aiDiscover` 和顶层 `search` 共用 `nlSearch` |

### 4.1 `rex-tmdb.js`

| 入口 | 参数和依赖 |
|---|---|
| `nowPlaying` | `type,page,language`。电影走 `movie/now_playing`，其他走 `tv/on_the_air` |
| `trending` | `time_window,language`。请求 `trending/all/{time_window}`，从 query 删除 `time_window` |
| `popular`、`topRated` | `type,page,language`。按类型选择 `movie` 或 `tv` 的 `popular`、`top_rated`，从 query 删除 `type` |
| `categories` | `with_genres,type,with_origin_country,sort_by,page,language`。调用 `discover/{type}`，含影视类别映射、`belongTo` 条件和日期排序字段转换 |
| `networks` | `with_networks,type,sort_by,page,language`。剧集使用 `discover/tv`。声明支持的观影渠道切换为电影时走 `discover/movie`，变换为 `with_watch_providers` 并设 `watch_region:"US"` |
| `companies` | `with_companies,sort_by,page,language`，调用 `discover/movie` |
| `list` | `url`。添加 `view=grid`，用 `Widget.http.get` 发 `Referer`、`User-Agent`；`Widget.html.load` 解析 `[data-id][data-media-type]` 与 `/movie/{id}`、`/tv/{id}` 链接，去重产出简条目 |
| `regionalSeries`、`regionalVariety` | `language,region`。读取 Rex CDN `/scripts/datas/rex/regional-tv/latest.json` 及 `/{YYYYMMDD}/{region}_{category}.json` |
| `trendingMovies`、`latestMovies` | CDN `/scripts/datas/rex/douban/latest_{category}.json`，失败或空时回退 `douban_{category}_enriched_{YYYYMMDD}.json` |

TMDB 桥响应为 `{results:[...]}`，脚本映射 `id,title,description,releaseDate,backdropPath,posterPath,rating,mediaType,genreTitle` 和 `type:"tmdb"`。未强制 `mediaType` 时会过滤人物等类型。片单仅返回 `{id:"movie.123",type:"tmdb"}` 形式。地区 feed 接受 `{schemaVersion:1,category,region:{id},items}`，按 UTC 回退 7 日，过滤后最多取 40 项。非欧美地区为空时回退欧美，综艺少于 20 项时合并欧美候选。豆瓣 feed 接受扁平条目或 `{douban_info,tmdb_info}`，以 TMDB ID 去重和筛电影。

**离线已通过**趋势端点及参数改写、人形结果过滤、随包 Cheerio 片单去重、`zh-Hant` 地区路由。  
[TMDB 列表元数据](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/rex-tmdb.js:635) · [TMDB 映射与片单](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/rex-tmdb.js:1160) · [地区及豆瓣数据源](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/rex-tmdb.js:1461)

### 4.2 `bangumi.js`

只使用 `Widget.http.get` 和 `console`。共同根地址为 Rex CDN `/scripts/datas/rex/anime/`。

| 入口 | 参数及上游负载 |
|---|---|
| `dailySchedule(params)` | 声明 `day`，接受 `today` 或中文星期。还读取未声明的 `maxItems`，默认 `50`。`latest.json` 以中文星期为键。代码有按本地日期取 `bangumi_enriched_{YYYYMMDD}.json` 的回退 |
| `trending(params)` | `latest_bangumi_trending.json`，使用扁平数组 |
| `ranking(params)` | `latest_bangumi_rank.json`，使用扁平数组 |
| `seasonal(params)` | `latest_bangumi_seasonal.json`，使用扁平数组 |
| `category(params)` | `cat` 取 `tv/web/movie/ova`，默认 `tv`，读 `latest_bangumi_cat_{cat}.json` |

映射前要求每项有 `bangumi_name,bangumi_url,tmdb_info.id`。输出为 TMDB 型 `MediaItem[]`，默认 `mediaType:"tv"`。原样 JS 还会产出 `bangumiUrl,tmdbInfo,hasTmdb,seasonInfo,originalTitle,popularity,voteCount`。扁平列表额外产出 `bangumiRating,bangumiRank`。

**离线已通过**星期表映射和无 TMDB ID 条目过滤，并重现一处原脚本缺陷：日期回退的 `try` 内声明 `const dateStr`，对应 `catch` 又访问 `dateStr`。归档 HTTP Promise 一旦拒绝，`dailySchedule` 可能以 `ReferenceError` 结束。兼容验收应覆盖这个原样脚本结果。  
[Bangumi 元数据](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/bangumi.js:194) · [日期回退及格式转换](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/bangumi.js:296)

### 4.3 `danmu.js`

全局参数 `server` 为 `input`，空值由 JS 回退 `https://api.dandanplay.net`。支持一行一个地址、`名称,地址`、中文逗号和单行多 URL。去首尾空白、去尾部斜杠并按服务器地址去重。网络调用使用 `Widget.http.get/request`，设置 `Content-Type:application/json` 和 `User-Agent:RexWidgets/1.0.0`。

- **`searchDanmu(params)`** 对有正集号的请求以 `标题 SxxExx` 构造 `POST /api/v2/match`，发 `fileName, fileHash:null, videoDuration:0, fileSize:0, matchMode:"fileNameOnly"`，读取 `{isMatched,matches[]}`。另调 `GET /api/v2/search/anime?keyword=…`，读取 `{success,errorMessage?,animes[]}`，搜索结果空时询问 `/api/v2/search/episodes?anime=…`。按来源最多五个并行，评分、去重后取前五个。匹配结果可带单集数组，普通搜索结果优先使用 `bangumiId`，再用 `animeId`。
- **`getDetailById(params)`** 对已选真实作品先读 `/api/v2/bangumi/{id}` 的 `data.bangumi.episodes`，再尝试 `/match`，随后重新搜索及库内分集。已选作品可比较 ID 时要求 ID 匹配。输出分集数组，保留上游分集字段，并更新 `episodeId` 和展示标题。
- **`getCommentsById(params)`** 以 `commentId` 解析来源，调用 `/api/v2/comment/{id}?async=1&withRelated=true&chConvert=1`。只有响应状态缺省或为 2xx，且 `data.comments` 为数组时，才原样返回 `data`。`comments:[]` 是有效响应。无 ID 返回 `null`。失败会尝试下一个可用来源，全部失败则抛异常。
- **跨来源 ID。** 写法是 `encodeURIComponent(JSON.stringify({title,server})) + "__REX_DANMU_SERVER__" + id`。解码还接受仅包含服务器地址的旧格式。多来源、显式命名或已有来源绑定会触发绑定。`match-*` 合成番剧 ID 也需要保留。

**离线已通过**两个服务器返回相同数字 ID 的搜索、分集与弹幕往返，验证第三阶段只命中绑定来源，并验证无 `URL` 全局和无 `commentId` 的分支。  
[弹幕来源与绑定](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:146) · [弹幕搜索](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:428) · [分集与弹幕](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/danmu.js:769)

### 4.4 `nlsearch.js`

`aiDiscover` 声明 `cacheDuration:3600`，`keyword` 默认“随便推荐一点”。顶层 `search` 同样调用 `nlSearch(params={})`，但搜索关键词没有默认值。二者均声明 `language`，默认 `zh-CN`，以及宿主 `userId`。

函数取 `(params.keyword || params.query || "").trim()`，为空即抛出“请输入搜索描述”。对 `https://api.rexnow.tv/api/discovery/ai-search/search` 发送 JSON `POST`，body 为 `{query,userId,language}`。读取 `response.data`，要求 `success` 为真，返回内部 `data || []`。它直接透传结果，Windows 宿主仍应做 `MediaItem[]` 校验。网络和业务失败在 JS 层统一为“AI 搜索服务暂时不可用，请稍后再试”。该能力依赖 Rex 授权后端。

**离线已通过**搜索参数别名、去空白、请求体、结果透传和必填校验。  
[AI 入口声明与请求实现](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/nlsearch.js:160)

## 5. Windows 落地与验收

| 运行方式 | 对兼容实现的影响 |
|---|---|
| **rquickjs / QuickJS** | 首选。Rust 暴露同步函数，HTTP/TMDB 由异步任务完成后回到所属 JS executor，推进 Promise jobs。可使用 `AsyncRuntime`、`AsyncContext` 或独立运行线程。需将脚本调用与 Rust 异步网络生命周期绑在一起 |
| **Boa** | 可用纯 Rust 嵌入。先把官方脚本、随包 Cheerio、同步值互转、Promise 队列和日期夹具跑通，再确定覆盖率 |
| **V8** | 支持独立 isolate/context 和原生函数。可实现等价桥，Windows 打包和运行时集成成本高于小型嵌入引擎 |
| **WebView2 Worker** | 四个官方脚本可作为 classic worker script 运行。完整桥兼容需要在 Worker 内提供同一调用栈可见的同步存储、翻译与 HTML 包装，异步 Tauri `invoke` 用于 HTTP/TMDB。Worker 自带的 Web 全局可能改变外部脚本分支，需定义并验收兼容配置 |

四个官方模块未观察到 JSC 专有 JS 语法或 API。原版 JSC 专有部分位于 Swift 宿主的 `JSContext`、`JSValue`、`JSVirtualMachine` 及回调管理。**必须保留同步返回的部分是 `Widget.callSync`、存储、共享缓存、翻译和 `Widget.html.load`。** 把这些接口全部替换成异步 IPC 会改变第三方脚本的值类型和执行顺序。  
[rquickjs 嵌入与异步上下文](https://docs.rs/rquickjs/latest/rquickjs/) · [Boa](https://boajs.dev/) · [V8 嵌入](https://v8.dev/docs/embed) · [Tauri IPC](https://v2.tauri.app/concept/inter-process-communication/)

建议在 Windows 用同一组离线夹具验收每层，并将仍缺证据的表现放进原版对照测试：

| 层 | 验收条件 |
|---|---|
| 安装与调度 | 本地 JS、单 URL、清单三种入口均可安装。在干净全局中登记四个官方模块，12 个 TMDB、5 个 Bangumi、3 个弹幕入口和 AI 的双入口全部可调用。检查失败更新保留旧安装、成功更新使旧 VM 和结果缓存失效 |
| JS 桥 | 保留 `decodable:false` 的包装器差异，检验 JSON 字符串反序列化和真值 `error` 拒绝，检验同步存储的写后即读和 namespace 隔离。用 Cheerio 原包跑片单 |
| 传输 | 模拟 JSON、HTML、GB18030、base64、zlib、不同 Cookie 状态、拒绝跳转、20 秒缺省和 3–40 秒钳位。至少比较成功与 4xx/5xx 两条线结构 |
| 播放、字幕 | 独立夹具验证 stream 单对象和数组、头部映射、详情 `link` 与对象 ABI、`loadSubtitle` 候选数组及 `resolveSubtitleArchive.files` JSON 字符串和 `{fileName}`。归档选择限制在实际候选文件中 |
| 原版待对照 | 精确补测详情调用模式、元数据和 TTL 默认值、参数合并覆盖顺序、Cookie 生命周期、特殊响应体边界、字幕附加文件提示格式和私有 `player` 合同 |

上述 8 项离线检查已经覆盖四个官方脚本的代表性调用及 HTTP 包装器差异。以这些结果可开展 Windows 运行时实现。播放、字幕的原生静态合同已细化到候选数组和归档字符串 ABI，仍需用真实 Mac 宿主对照输入缺省、别名优先级和错误边界后，才能宣称全量第三方插件兼容。