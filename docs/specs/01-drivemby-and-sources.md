# Drivemby 与四类媒体源的 Windows 移植规格

**Windows 播放器可直接实现 Drivemby 的 Emby 兼容片库、百度和光鸭的云端片源播放，以及绑定本机 SMB 共享后的直读。** 115 另有经过二进制验证的原生 OpenAPI 路径。自动开通 Drivemby 并上报 SMB 目录，需要独立的合作方应用和服务端凭据。光鸭的英文展示名为 **`Guangya Cloud Drive`**，代码标识为 **`guangyapan`**。它是云盘，Drivemby 负责把其中的文件整理成媒体库。 [Rex 英文本地化](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/Library.strings:127) · [Drivemby 官方 OpenAPI](https://drivemby.com/console/openapi.json) · [光鸭官网](https://app.guangyapan.com/pan)

本文使用四种证据标记。**【Rex】** 表示在随包资源、Swift 反射或 ARM64 指令中核实。**【官方】** 表示服务商公开契约。**【移植】** 表示 Windows 实现选择。**【缺口】** 表示材料不足以确定线上行为。样本为 `tv.rexnow.app` 1.0.2 build 19，ARM64，SHA-256 为 `742aa89ba74d0bee9a82eff3da10b38322bacb84ed3badb6cffed4e369063b41`。本次以只读反汇编和资源解析复核已有报告，未运行 Rex、未调用需登录的业务接口、未修改项目文件。 [样本身份](/Users/neo/TestReverse/rex/analysis/evidence/identity.json) · [原生分析报告](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:84)

## 1. 架构与认证

| 路径 | 目录和凭据由谁管理 | Windows 数据流 |
|---|---|---|
| 百度 `baiduyun`、光鸭 `guangyapan`，经 Drivemby | 用户在 Drivemby 控制台绑定云盘，服务端扫描和刮削 | `Emby Items → PlaybackInfo → 云盘/CDN` |
| 115 `pan115`，经 Drivemby | 同上 | 同上 |
| 115 原生目录 | Rex 通过 115 扫码授权，直接枚举和取链 | `115 OpenAPI → 文件列表 → downurl → CDN` |
| SMB `smb`，本机目录 | Rex 保存本机共享配置，可向 Drivemby 上报索引 | `SMB 枚举 → Agent 快照/增量 → Emby 片库 → 本机匹配共享并读取` |

【Rex】`CatalogSourceType` 与 `MediaServerClientType` 均包含这四个标识。Rex 另有 `DrivembyDAVClient`，其字段为 `apiBase, authorization, scope`，其中 `DrivembyBindingScope` 有 `library, root, none`。本地化明确提供 Drivemby 库内的“文件浏览”，二进制可见 Basic、`PROPFIND`、`Depth`、`required-headers` 和 `DriveWorkInfo`。**【缺口】**该入口的完整 DAV URL、路径构造、手动匹配及重识别请求契约尚未恢复。Windows 海报墙和播放可以直接走下文的公开 Emby 接口。115 原生扫码和目录访问已证实，原生 115 目录能否按 SMB 相同方式上传到 Agent，仍需独立确认。 [Swift 字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:74408) · [Drivemby 接入报告](/Users/neo/TestReverse/rex/analysis/01-drivemby.md:15) · [Rex 文件浏览文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/Library.strings:914) · [Drivemby 支持的来源](https://drivemby.com/faq)

### 1.1 Drivemby 播放器会话

- **【官方】**媒体库基址默认 `https://drivemby.com/emby`，根路径也兼容。示例 `POST /emby/Users/AuthenticateByName`，JSON 为 `{ "Username": "<邮箱>", "Pw": "<连接密码>" }`，`Password` 是兼容别名。响应含 `User`、`AccessToken`、`ServerId`、`SessionInfo`。保存 `User.Id` 与 `AccessToken`。连接密码来自控制台“播放器连接”或合作方票据兑换。后续发送 `X-Emby-Token: <AccessToken>` 或 `Authorization: Bearer <AccessToken>`。`POST /emby/Sessions/Logout` 注销当前会话。公开契约未列独立 refresh token 路由。收到 401 后可用有效连接密码重新登录，密码失效时由用户更新，或由已登记合作方重新兑换。 [官方认证契约](https://drivemby.com/console/openapi.json)
- **【Rex】**通用媒体服务器客户端包含 `X-Emby-Authorization` 及 `MediaBrowser Token="…"` 构造，设备字段为 `Client`、`Device`、`DeviceId`、`Version`，也可见 `X-Emby-Token`。定位于 `0x102be0aac`，登录路径与表单字段位于 `0x102b05fa0` 附近。**【移植】**安装时生成稳定随机 `DeviceId`，以自身产品名、设备名和版本上报。`DeviceId`、`User.Id`、`agentId`、`MediaSource.Id` 和 `PlaySessionId` 分开存储。 [Mach-O 静态字符串](/Users/neo/TestReverse/rex/analysis/evidence/native-strings.json) · [媒体服务器模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:75896)

### 1.2 合作方开通和 Agent 授权

| 调用方 | 根路径端点 | 请求与响应 |
|---|---|---|
| 合作方后端【官方】 | `POST /partner/v1/accounts` | JSON 必填 `email,emailVerifiedAt,externalUserId,scopes`。`emailVerifiedAt` 为日期时间，`scopes` 取 `agent:register`、`connections:write`。可选 `readyWebhook,trial`。返回 `accountId,email,created,grant,grantExpiresIn`。 |
| 客户端【Rex＋官方】 | `POST /partner/v1/grant/redeem` | JSON `grant,agentId,name,deviceName,version,rotateConnection`。申请 Agent 时需要 `agentId,name`。`agentId` 是来源级稳定 ID，长度 8–64，字符集 `[A-Za-z0-9_-]`。票据约 5 分钟有效、单次使用。返回 `email,token,driveAccountId,heartbeatSec,connectionPassword`。按授权范围和现有连接情况，`token` 或 `connectionPassword` 可为 `null`。 |
| Rex 私有开通【Rex】 | `https://api.rexnow.tv/api/license/drivemby/provision` | 存在 `deviceCheckToken,deviceCheckEnvironment` 请求模型及 `grant,email,created,pushInviteCode` 响应模型。相关文案含 Apple 设备验证。Windows 独立客户端可使用控制台连接密码，自动开通则接自有合作方后端。 |

【官方】`accounts` 的签名头为 `X-Drivemby-App`、`X-Drivemby-Timestamp`、`X-Drivemby-Nonce`、`X-Drivemby-Signature`。时间戳为 Unix 秒，允许 5 分钟偏差。nonce 为 16–64 位，由字母、数字、`_`、`-` 组成，10 分钟内唯一。签名为小写十六进制的 `HMAC-SHA256(appSecret, appId + "\n" + timestamp + "\n" + nonce + "\n" + hex(sha256(rawBody)))`，发送签名时使用的同一份请求体字节。`appSecret` 留在后端。兑换凭 `grant`，公开契约要求该步骤无需鉴权头。Agent 请求使用 `Authorization: Bearer <token>`、`Accept: application/json`，有 JSON body 时加 `Content-Type: application/json`。 [官方合作方契约](https://drivemby.com/console/openapi.json) · [Rex 开通模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:45759) · [Rex Agent 请求证据](/Users/neo/TestReverse/rex/analysis/evidence/native-disassembly-findings.json:89)

【官方】Agent 401 走重新开通及兑换。媒体库 401 先确认连接密码是否有效。合作方确需重签密码时传 `rotateConnection: true`，这会作废旧密码。`invalid_grant` 要重新申请票据。`app_revoked` 需要用户在控制台重新允许。`drive_limit`、`agent_in_use` 须解决来源名额或 ID 冲突。`vip_required` 及 `trial_*` 属于权益状态。Rex 私有的 `/api/access/renew` 属于 Rex 账号体系，Drivemby 播放器客户端使用上述连接密码恢复会话。 [官方错误处理](https://drivemby.com/console/openapi.json) · [Rex 后端路由](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:114)

## 2. Agent 目录上报和刮削

所有 Agent 路径的基址为 `https://drivemby.com`，使用 Agent Bearer token。以下请求与响应为 **【官方】**。同名的 `heartbeat`、`snapshot/*`、`changes`、`status`、`unregister` 在 Rex 二进制也有调用证据。 [官方 Agent 契约](https://drivemby.com/console/openapi.json) · [Rex 路由地址](/Users/neo/TestReverse/rex/analysis/evidence/native-disassembly-findings.json:89)

| 方法与路径 | 请求 | 响应 |
|---|---|---|
| `POST /agent/v1/heartbeat` | `version,mounts,phase,access,status`。Rex 编码器也有 `message` | `commands: [{type,ref}], heartbeatSec, needSnapshot`。`type` 为 `full_snapshot`、`rescan`、`update` |
| `POST /agent/v1/snapshot/begin` | 无业务字段，可按 Rex 的空对象方式发 `{}` | `{epoch: int64}` |
| `POST /agent/v1/snapshot/batch` | `{epoch,items: Node[]}`，每批最多 5,000，父目录先于子节点，可 gzip | `{ok: boolean}` |
| `POST /agent/v1/snapshot/commit` | `{epoch}` | `{ok,videos,folders}`，提交后本轮缺失的节点视为删除 |
| `POST /agent/v1/changes` | `{upserts: Node[],deletes: string[]}`。删除项为 `ref`。两组各最多 5,000，可 gzip | `{ok: boolean}` |
| `GET /agent/v1/status` | 无 body | `state,videos,folders,lastSnapshotAt,lastSeenAt,units,works,membership,trial`。`units` 为 `total,matched,unmatched,pending`；`state` 为 `uploading / waiting / recognizing / done`；`membership` 为 `vip / trial / free` |
| `POST /agent/v1/unregister` | `{}` | `{ok: boolean}`，移除来源及整理结果，令牌失效 |
| `POST /agent/v1/content` | 可选 NFO 文本上报，每项 `ref,hash,kind,body`，`hash` 为全文小写 SHA-1，每次最多 200 项且 body 不超过 256 KB | `{ok,accepted}`。公开契约提供此路由，当前样本的目录上报调用未证实使用它 |

**心跳字段有两处应按本次二进制复核修正旧报告。** `0x102a16b64` 把 `lan` 写入首条 `Line.id`，`0x102a16c00` 把 `rex-1` 写入心跳的 `version`，常量 `0x1030ac6e0` 为 `source`，用于 `access.mode`。心跳响应解码器在 `0x1029b5140` 后分两段构造完整的 `needSnapshot`，`needSnap` 是前八个内联字节。Windows 可用自有版本字符串和符合公开格式的线路 ID。SMB 示例中的 `kind` 是公开枚举值，属移植选择。 [旧报告对应段落](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:95) · [Swift 心跳模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:74932) · [官方心跳契约](https://drivemby.com/console/openapi.json)

```json
{
  "version": "windows-client-1",
  "mounts": [{"name": "Movies", "mode": "remote", "kind": "dir"}],
  "access": {
    "mode": "source",
    "lines": [{
      "id": "lan",
      "name": "LAN",
      "baseUrl": "smb://nas.example:445",
      "auth": {"type": "none"}
    }],
    "mountPaths": {"Movies": "/Video"}
  }
}
```

`Node` 为 `{ref,parentRef,name,isDir,size?,mtime?}`。`ref` 最大 1,000 字节，首段为挂载名。根节点示例 `{ref:"Movies",parentRef:"",name:"Movies",isDir:true}`。子节点的 `ref` 等于 `parentRef + "/" + name`。文件 `size` 为字节、`mtime` 为 Unix 秒。上报目录、视频、NFO 和支持的字幕后缀 `srt,ass,ssa,vtt`。纯 SMB 线路使用云端海报，避免上报播放器无法通过 HTTP 读取的本地图片。Rex 另有跳过 `@eadir` 的过滤分支。 [Rex 扫描证据](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:95) · [官方目录上报](https://drivemby.com/console/openapi.json)

**【移植】**按来源串行执行 `heartbeat → 扫描 → 全量或增量 → status`。只有 `commit` 或相应增量批次确认成功后才推进本地签名基线。目录访问失败和目录为空须区分，避免把临时断网转成删除。`409 stale_epoch` 重新开始全量，429 使用 `Retry-After`，公开配额为每来源每天最多 6 次全量。普通断开只停止同步。用户选择同时删除服务端内容时才调用 `unregister`。 [官方同步语义](https://drivemby.com/console/openapi.json) · [Rex 断开和退出行为](/Users/neo/TestReverse/rex/analysis/01-drivemby.md:100)

## 3. Emby 兼容片库、播放和观看状态

表中路径相对 `https://drivemby.com/emby`。`{uid}` 为当前令牌对应的 `User.Id`，`{id}` 按端点为作品、系列或单集的 `Id`。`ItemList` 为 `{Items: Item[],TotalRecordCount: integer}`，总数是过滤后的总数。除另标外均为 **【官方】**。 [官方媒体库 OpenAPI](https://drivemby.com/console/openapi.json)

| 功能 | 方法与路径 | 参数与结果 |
|---|---|---|
| 探测与账号 | `GET /System/Info/Public`、`GET /Users/Public`、`GET /System/Info`、`GET /Users/{uid}`、`GET/POST /System/Ping` | 公开探测返回服务器信息，认证后可查当前用户 |
| 备用线路 | `GET /System/Ext/ServerDomains` | `{ok,data:[{name,url}]}` |
| 分类与海报墙 | `GET /Users/{uid}/Views` | `ItemList`。入口 `Type=CollectionFolder`，电影 `CollectionType=movies`，剧集 `tvshows`。用分类 `Id` 作 `ParentId` |
| 列表、搜索、收藏筛选 | `GET /Items` 或 `GET /Users/{uid}/Items` | 下述通用列表参数，返回 `ItemList` |
| 详情 | `GET /Users/{uid}/Items/{id}` | 返回单个 `Item`，附 `Images` 完整候选 |
| 最新入库 | `GET /Users/{uid}/Items/Latest?Limit=` | 返回 `Item[]`，默认 20，最多 200 |
| 季 | `GET /Shows/{id}/Seasons` | `{id}` 为 `Series.Id`，返回 `ItemList` |
| 分集 | `GET /Shows/{id}/Episodes` | 通用列表参数，加 `SeasonId`、`Season`、`UserId`。`Season=0` 为特别篇 |
| 下一集 | `GET /Shows/NextUp?SeriesId=` | `SeriesId` 可选，返回 `ItemList`，排除已在继续观看中重复出现的条目 |
| 图片 | `GET/HEAD /Items/{id}/Images/{type}[/{index}]` | 可选 `tag`，`index` 从 0 起。`type=Primary / Backdrop / Logo`。返回图片或 302 |
| 用户头像 | `GET/HEAD /Users/{uid}/Images/{type}[/{index}]` | `Primary`，索引 0，可选 `tag` |
| 统计、类型、制作方 | `GET /Items/Counts`、`GET /Genres`、`GET /Studios` | 后两者用 `StartIndex,Limit` 分页 |
| 相似作品与附加片段 | `GET /Items/{id}/Similar`、`GET /Videos/{id}/AdditionalParts` | 相似作品返回列表。当前附加片段为空 |
| 取流 | `GET/POST /Items/{id}/PlaybackInfo` | `UserId,MediaSourceId,PlaybackUserAgent`。GET 用 query，POST 可用 JSON。响应 `{MediaSources,PlaySessionId}` |
| 兼容取流入口 | `GET/HEAD /Videos/{id}/stream`、`GET/HEAD /Videos/{id}/stream.{ext}`、`GET/HEAD /Items/{id}/Download` | 可指定 `MediaSourceId`，云盘来源通常 302。对于 SMB，stream 会返回 `409 smb_source` |

**通用列表 query** 包含 `ParentId,Recursive,IncludeItemTypes,SearchTerm,Ids,AnyProviderIdEquals,IsPlayed,IsFavorite,IsWatchlisted,Filters,SortBy,SortOrder,GroupItemsIntoCollections,Genres,Studios,StartItemId,StartIndex,Limit`。`StartIndex` 默认 0，`Limit` 默认 50、最大 200。`IncludeItemTypes`、`Ids`、`Genres`、`Studios` 和 `SortBy` 支持逗号分隔。`AnyProviderIdEquals` 示例 `Tmdb.157744,Imdb.tt1234567`，最多 100 个。`Filters` 支持 `IsPlayed,IsUnplayed,IsFavorite,IsFavoriteOrLiked`。排序方向为 `Ascending / Descending`，排序键为 `SortName,DateCreated,DateAdded,PremiereDate,ProductionYear,DatePlayed,DateWatchlisted,PlayCount,ParentIndexNumber,IndexNumber`。合集用 `BoxSet.Id` 继续浏览。 [官方列表参数](https://drivemby.com/console/openapi.json)

### 3.1 元数据、演职员与媒体来源

| 模型 | 线协议字段与实现要点 |
|---|---|
| `Item`【官方】 | `Id,Name,Type,IsFolder,ServerId,ParentId,CollectionType,SortName,Overview,ProductionYear,PremiereDate,DateCreated,RunTimeTicks,ProviderIds,Genres,Studios,ImageTags,BackdropImageTags,UserData,MediaSources`。`Type` 为 `CollectionFolder / Movie / BoxSet / Series / Season / Episode / Video / Folder`。`ProviderIds` 为字符串字典，示例键 `Tmdb`。 |
| 剧集层级【官方】 | `SeriesId,SeriesName,SeasonId,SeasonName,ParentIndexNumber,IndexNumber,IndexNumberEnd,ChildCount`。季条目的 `IndexNumber` 是季号。单集的 `ParentIndexNumber` 是季号，`IndexNumber` 是集号，`IndexNumberEnd` 表示多集合并文件终点。 |
| `Images[]`【官方】 | `ImageType,ImageIndex,ImageTag,Path,Url,Width,Height,Language,IsTextless`。详情返回新的 `ImageTag` 时更新图片请求和缓存键。单集 `Primary` 为剧照。 |
| 演职员与补充元数据【Rex／缺口】 | Rex 的通用 `MediaServerItem` 可解码 `People,Studios,Genres,RemoteTrailers,Chapters,CommunityRating,RecursiveItemCount` 等。`People[]` 对应 `Id,Name,Role,Type,PrimaryImageTag`。Rex 通用客户端请求含 `People,Studios,ProviderIds,Chapters` 的 `Fields`。Drivemby 公开 `Item` schema 未承诺 `People`，也未列独立人物详情端点。可兼容解码服务端额外提供的字段，演员功能所需的额外元数据应按实际响应或独立元数据源处理。 |
| `MediaSource`【官方】 | `Id,Name,Type,Protocol,IsRemote,Container,Size,Path,DirectStreamUrl,RequiredHttpHeaders,SupportsDirectPlay,SupportsDirectStream,SupportsTranscoding,MediaStreams,Origin`。`Origin` 为 `{Drive,Directory?,FileName}`，`Drive` 用于展示，按不透明字符串处理。`SupportsTranscoding` 在公开 Drivemby 契约中恒为 `false`。 |
| `MediaStreams[]`【Rex＋官方】 | 保留 `Index,Type,Codec,Path,DeliveryUrl,IsExternal,IsExternalUrl,IsTextSubtitleStream,DisplayTitle,Language,IsDefault,BitRate,Width,Height,Channels,ChannelLayout,SampleRate,VideoRange,VideoRangeType,Profile,RealFrameRate,ColorSpace,ColorPrimaries,BitDepth` 等可选字段。SMB 外挂字幕按其 `Path` 从共享读取。 |

ID 应按不透明字符串处理。Rex 的通用解码允许部分 ID 以整数输入，Windows 可在解码边界转换为字符串。TS 经过 IPC 传输 64 位字节数和 ticks 时使用十进制字符串，在 Rust 按 `u64` 或 `i64` 解析。协议约定 `1 秒 = 10,000,000 ticks`。 [Drivemby 对象定义](https://drivemby.com/console/openapi.json) · [Rex MediaServer Swift 模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:76132) · [Rex 线协议字符串](/Users/neo/TestReverse/rex/analysis/evidence/native-strings.json)

### 3.2 进度、收藏、待看与历史

| 功能 | 方法与路径 | 请求和结果 |
|---|---|---|
| 开始、进度、停止 | 分别 `POST /Sessions/Playing`、`POST /Sessions/Playing/Progress`、`POST /Sessions/Playing/Stopped` | 同一登录会话。JSON 必填 `ItemId,PlaySessionId`，始终附上选定的 `MediaSourceId`，按事件带 `PositionTicks,IsPaused`。开始事件建立历史，进度和停止保存位置。 |
| 播放心跳 | `POST /Sessions/Playing/Ping` | 兼容成功响应，进度通过 `Progress` 更新。 |
| 继续观看 | `GET /Users/{uid}/Items/Resume` | `StartIndex,Limit`，返回 `ItemList`。 |
| 隐藏或恢复续播 | `POST /Users/{uid}/Items/{id}/HideFromResume?Hide=true` | `Hide=false` 恢复，返回 `UserData`，保留进度。 |
| 收藏 | `POST/DELETE /Users/{uid}/FavoriteItems/{id}` | 空 body 或 `{}`，返回 `UserData`。查询用 Items 的 `IsFavorite=true`。 |
| 已看 | `POST/DELETE /Users/{uid}/PlayedItems/{id}` | 返回 `UserData`。两种操作都会清空该条目的续播位置。 |
| 待看 | `POST/DELETE /Users/{uid}/WatchlistItems/{id}`、`GET /Users/{uid}/Watchlist` | 写入为空 body 或 `{}`。列表返回 `ItemList`，默认 `DateWatchlisted / Descending`。状态字段为 `UserData.IsWatchlisted`。 |
| 历史 | `GET /Users/{uid}/PlaybackHistory` | `Cursor` 或 `StartIndex` 二选一，可选 `Limit,SearchTerm,ItemId`。返回 `{Items,TotalRecordCount,NextCursor}`。 |
| 删除或清空历史 | `DELETE /Users/{uid}/PlaybackHistory/{historyId}`、`POST /Users/{uid}/PlaybackHistory/Clear` | 单条用历史 `Id`。批量用 JSON `{Before:<日期时间>}`，含截止边界。独立保留收藏、待看、已看及续播位置。 |

`UserData` 为 `Key,IsFavorite,IsWatchlisted,Played,PlaybackPositionTicks,PlayCount,LastPlayedDate?,PlayedPercentage?`。`HistoryEntry` 为 `Id,ItemId,Name,MediaSourceId,SourceName,Client,DeviceName,StartedAt,StoppedAt,PlaybackPositionTicks,RunTimeTicks,Completed,PlayedPercentage`。收藏、待看、已看、续播和历史各有独立语义。自动已看由服务端判定，客户端上报的 `RunTimeTicks` 无法替代服务端可信时长。Rex 静态材料中有 `serverWatchlist`、`serverHistory`、`serverFavorites` 等刷新类别，也有预先加载及本地记录模型。具体重放策略属于 Windows 实现。 [官方观看状态与历史](https://drivemby.com/console/openapi.json) · [Rex 观看记录字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:31145)

### 3.3 选源与 URL 解析

1. **【官方】**先确定实际播放器 UA，再调用 `PlaybackInfo`。用返回的 `MediaSource.Id` 选版本。云盘来源直接使用绝对 `DirectStreamUrl` 或 `Path`，将 `RequiredHttpHeaders` 作为该地址的播放请求头。保留同次响应的 `PlaySessionId`，签名链接失效后重新取链。
2. **【Rex】**通用客户端可解码 `XOriginDirectStreamUrl`，播放分支使用内部 `originDirectStream`、`originalSTRMPath` 和 `linkedShares` 识别 `smb`、`http`、`https` 本机来源。命中本机共享后使用对应 Provider 直读，外挂字幕复用共享访问。应匹配而未命中时报告 `library.drivemby.shareMissing`。
3. **【移植】**把“从 Drivemby 获得的 HTTP 媒体地址”和“需要匹配本机凭据的共享地址”建为不同类型。HTTP 头按来源作用域应用，重定向时按目标域和所需头决定转发。遇到来源中的 STRM 或相对地址，基于可信服务器和有效 scheme 解析。先支持公开 `PlaybackInfo` 返回形式。Rex 内部 `directPlaySTRM`、`nonDirectSTRM`、`staticFallback` 等候选的完整优先顺序仍有信息缺口。 [官方 PlaybackInfo 契约](https://drivemby.com/console/openapi.json) · [Rex 本地共享路由](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:102)

## 4. 百度网盘 `baiduyun`

**【Rex】**本地化记录了 API Key、后端持有 Secret Key、换 token 和刷新要求。当前样本中确认了来源枚举及经 Drivemby 添加的产品路径。未找到可归属于 Rex 的百度原生目录、Cookie、扫码或取链实现。对 Drivemby 来源，Windows 使用第 3 节的会话和播放头。独立百度 Provider 可采用以下 **【官方】** SDK 契约。 [Rex 百度授权文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/Library.strings:203) · [Drivemby 网盘绑定指南](https://drivemby.com/guides/get-started)

| 操作 | 百度官方 SDK 契约 |
|---|---|
| 目录授权 | 系统浏览器打开 `GET https://pan.baidu.com/union/oauth/authorize`。参数 `client_id,redirect_uri,state,response_type=code,scope=basic,netdisk,authorization_type=directory`。回调校验 `state`。 |
| 换凭证 | `GET https://pan.baidu.com/xpan/oauth/get?method=token`，加 `client_id,client_secret,code,redirect_uri,state`。根对象含 `errno,request_id,server_time`，`data` 含 `access_token,refresh_token,expires_in,scope,authorized_paths,redirect_uri`。Windows 产品可把换取步骤放在自身后端。 |
| 列目录 | `GET https://pan.baidu.com/rest/2.0/xpan/file?method=list&access_token=…`。参数 `dir`，可选 `order=name/time/size,desc=0/1,start,limit,web,folder,showempty`。根目录 `/`。返回 `errno,list,request_id,guid`。条目含 `fs_id,path,server_filename,isdir,category,size,md5,server_ctime,server_mtime,local_ctime,local_mtime`，以及可选 `thumbs,dir_empty`。 |
| 元数据与直链 | `GET https://pan.baidu.com/rest/2.0/xpan/multimedia?method=filemetas&dlink=1&access_token=…`。`fsids` 为 JSON 数组序列化后的 query，最多 100 个，可选 `extra=1`。返回 `errno,list[]`，每项含 `fs_id,path,filename,size,md5,dlink,isdir,category,thumbs?`。 |
| 播放请求 | `GET` 服务端签发的 `dlink`，保留签名 query。官方 SDK 的下载 UA 是 `pan.baidu.com`，下载路径经 SDK 的认证传输追加 `access_token`。自行实现时将令牌限定在百度授权的目标上。该 SDK 的取链流程未要求 Cookie 或 Referer。 |

**【缺口】**官方 Go SDK 的此目录授权模式返回 `refresh_token`，当前 SDK 文档说明临近过期时重新授权，尚未执行自动刷新。本次未核实该模式对应的专用刷新 URL，也未核实 Rex 或 Drivemby 上游采用的扫码、Cookie、转码 HLS 和 Range 能力。独立 Provider 可先交付官方目录授权和原文件下载，过期采用已证实的重授权路径，播放前测试 `206` 和拖动行为。经 Drivemby 播放时直接应用该次返回的 `RequiredHttpHeaders`。 [百度官方 SDK 授权](https://github.com/baidu-netdisk/baidu-drive-sdk-go#认证与凭证) · [SDK 列表模型](https://pkg.go.dev/github.com/baidu-netdisk/baidu-drive-sdk-go/baidudriver/api#ListParams) · [SDK 文件元数据](https://github.com/baidu-netdisk/baidu-drive-sdk-go/blob/v0.2.0/baidudriver/api/download_meta.go) · [SDK 下载实现](https://github.com/baidu-netdisk/baidu-drive-sdk-go/blob/v0.2.0/baidudriver/api/download_file.go)

## 5. 115 网盘 `pan115`

**【Rex】**`Pan115Login` 与 `Pan115DriveFileProvider` 证实扫码 OpenAPI 为独立路径。取码位于 `0x102c13a24`，轮询位于 `0x102c14194`，换 token 位于 `0x102c14688`，列表 query 位于 `0x102c09010`，取链位于 `0x102c0a950` 附近。请求构造器 `0x102c15720` 可见 `GET`、`POST`、`User-Agent: Rex/1.0`、Bearer 头和表单类型。以下列出该实现的线协议。 [原生 115 分析](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:110) · [115 字段与错误类型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:77245)

| 操作 | 方法、路径与字段 |
|---|---|
| 申请二维码 | `POST https://passportapi.115.com/open/authDeviceCode`，表单 `client_id, code_challenge, code_challenge_method=sha256`。Rex 对 verifier 的 SHA-256 摘要调用 Foundation 标准 Base64 编码，移植应将 Base64 值按表单规则转义。成功数据 `uid,time,sign,qrcode`。 |
| 轮询 | `GET https://qrcodeapi.115.com/get/status/`，query `uid,time,sign`。读 `data.status`，`0` 等待、`1` 已扫码待确认、`2` 已确认。Rex 有 `-1` 过期和 `-2` 取消分支。用户终止、过期或取消后停止轮询。 |
| 换取令牌 | `POST https://passportapi.115.com/open/deviceCodeToToken`，表单 `uid,code_verifier`。成功数据解析 `access_token,refresh_token`。 |
| 目录列表 | `GET https://proapi.115.com/open/ufile/files`，`Authorization: Bearer <access_token>`。Rex query 为 `cid,type=0,limit=500,offset,cur=1,show_dir=1,stdir=1`，内部 `root` 序列化成 `cid=0`。处理路径 ID 去重和页间变化。 |
| 原文件直链 | `POST https://proapi.115.com/open/ufile/downurl`，Bearer，表单 `pick_code`。响应从 `data` 中取文件对象的 `url.url`。按所请求条目的文件 ID 或 pick code 关联结果，传给播放器时沿用该次取链使用的 UA。 |

115 API 状态单独解码 `state,code,errno,data`，HTTP 200 仍可能是业务失败。`Pan115File` 的线协议键为 `fid,pid,fn,fc,pc,sha1,thumb,fco,upt,fs,file_size,size,fsize,s`。它们对应文件 ID、父目录 ID、名称、文件/目录类别、pick code、哈希、缩略图、时间及大小字段。大小兼容多个键，ID 保留字符串。Rex 单独处理 `pagination` 和 `fileUnavailable`，目录变化后应重新枚举，取链失效后重新定位文件或取链。 [115 CodingKeys](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:77317) · [115 开放平台](https://open.115.com/)

**【Rex／缺口】**Rex 另保存 `Pan115CredentialReference.credentialID`，存在 `source-credential`、`rex115:` 字符串、`Pan115BackendCredential {access_token,expiresAt}`，并有服务端保管和刷新文案。私有 JWT/令牌托管接口的完整路由、115 的实际部署限额、签名 URL 有效期和业务码全集未核实。没有证据表明该原生路径使用 Cookie、Referer 或转码 HLS。**【移植】**使用自身审核通过的 `client_id`，以账户为单位串行刷新和限定请求并发，429 尊重 `Retry-After`，授权失效时回到扫码，避免并发反复刷新或通过替换客户端身份重试。 [Rex 115 凭据模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:49250) · [Rex 115 配置文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/Library.strings:201) · [115 平台服务规则](https://115.com/agreement.html)

## 6. 光鸭云盘 `guangyapan`

### 6.1 经 Drivemby 接入

**【Rex＋官方】**简中为“光鸭云盘”，英文为 `Guangya Cloud Drive`。Swift 来源枚举与 Drivemby 取链协议都使用 `guangyapan`。用户在 Drivemby 绑定光鸭并选择目录，Windows 用同一套 `Views → Items → PlaybackInfo` 浏览和播放。Drivemby 管理其上游授权，客户端保存自身的 Emby 会话。**【缺口】**Rex 1.0.2 包中找到光鸭来源枚举、自有 `client_id`、服务端签名密钥及登记回调提示，未定位到执行独立光鸭登录或列表调用的 Provider。 [Rex 光鸭标识](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:74420) · [Rex 授权提示](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/Library.strings:205) · [Drivemby 光鸭契约](https://drivemby.com/console/openapi.json)

**【官方】**还有可选的光鸭取链协议 `dmb-tls-relay-v1`。它只替换指定 `MediaSource` 的播放 URL 和头，视频仍由播放器直接请求 CDN。普通 Windows 客户端可以使用 `PlaybackInfo`，有适配需求时按以下契约实现。当前 Rex 样本是否调用这组接口未验证。 [官方客户端取链协议](https://drivemby.com/console/api-docs.html)

| 步骤 | 契约 |
|---|---|
| 能力 | `GET https://drivemby.com/open/v1/playback/capabilities`。以 Emby token 鉴权。检查 `version=1`、`protocol=dmb-tls-relay-v1`、`providers` 含 `guangyapan`、`target` 为 `openapi.guangyapan.com:443`。合作方签发连接另有 `playback:tunnel` scope 要求。 |
| 单次票据 | `POST /open/v1/playback/tickets`，JSON `{itemId,sourceId}`，两者取自相同片库条目和选定 `MediaSource.Id`。返回 `ticket,expiresAt,websocketPath,protocol,target,deadlineMs,maxBytes,maxFrameBytes,maxResponseBytes`。 |
| 取链通道 | `wss://drivemby.com/open/v1/playback/tunnel`，同一 Emby 会话加 `X-Drivemby-Tunnel-Ticket`。服务端发 `connect(channel,host,port)`，Rust 核对唯一允许的上游并建立 TCP，再发 `ready(channel)`。双向二进制为 4 字节大端 channel 加 TLS 密文。控制消息包括 `eof,disconnect,cancel,error`。按能力响应限制字节、时限和并发。 |
| 播放结果 | 收到 `result` 才算成功。字段 `itemId,sourceId,sourceVersion,url,headers,expiresAt`。校验来源一致，释放 TCP/WSS，使用短期 HTTPS 地址和随附头播放，沿用原 `PlaySessionId`。网络类失败可回普通 `PlaybackInfo`。 |

### 6.2 独立光鸭 Provider

以下为 **【官方】**光鸭盘 OpenAPI v1.3，适用于 Windows 产品使用自身注册应用直连光鸭。生产业务基址 `https://openapi.guangyapan.com`，账号基址 `https://openapi-account.guangyapan.com`。业务请求加 `x-client-id` 和 `Authorization: Bearer <access_token>`，POST JSON 加 `Content-Type: application/json`，响应 `{code,msg,data}`，常规成功 `code=0`。 [光鸭授权文档](https://github.com/guangyapan/agent-skills/blob/master/skills/guangyapan-open-api/references/authentication.md) · [光鸭业务接口](https://github.com/guangyapan/agent-skills/blob/master/skills/guangyapan-open-api/references/business-api.md)

| 操作 | 端点与模型 |
|---|---|
| Windows Device Code | 应用后端 `POST {openapi}/v1/auth/device/code`。JSON `client_id,project_id,scope?`，头 `x-client-id,x-device-id,x-project-id,timestamp,sign`。平台校验已登记的服务端出口。`sign` 为小写 MD5 十六进制，原文 `client_id={client_id}&timestamp={timestamp}&secret={sign_secret}`。响应 `device_code,user_code,expires_in,interval,verification_url,verification_uri_complete`。 |
| 轮询 token | App `POST {account}/v1/auth/token`，头 `x-client-id,x-device-id,x-project-id`，JSON `grant_type=urn:ietf:params:oauth:grant-type:device_code,device_code,client_id`。处理中可返回纯文本 `authorization_pending`，按 `interval` 轮询。成功含 `token_type,access_token,refresh_token,expires_in,sub`。 |
| Web OAuth | `GET https://www.guangyapan.com/oauth/`，参数 `client_id,response_type=code,scope=user offline,redirect_uri,state,code_challenge,code_challenge_method=S256`。回调校验 `state`，随后调用账号 `/v1/auth/token`，JSON `client_id,grant_type=authorization_code,code,code_verifier,redirect_uri`。 |
| 刷新 | `POST {account}/v1/auth/token`，头 `x-client-id`，JSON `client_id,grant_type=refresh_token,refresh_token`。业务码 `117` 时刷新一次后重试。返回新 refresh token 时原子替换。 |
| 目录 | `GET /openapi/v1/file/get_file_list`。`pageSize` 必填，`page` 默认 0，另可传 `parentId,orderBy,sortType,fileTypes,resType`。`orderBy` 为 `0` 名称、`1` 大小、`2` 创建、`3` 更新、`4` 扩展名，`sortType=0/1` 为升/降序，`resType=0/1/2` 为未知/文件/目录。`data={total,list}`，条目 `fileId,fileName,fileSize,bizId,parentId,depth,mineType,fileType,resType,ext,ctime,utime,fullParentIds,thumbnail`。`mineType` 保留原拼写。 |
| 文件详情 | `GET /openapi/v1/file/get_file_detail?fileId=`，`data` 含 `fileInfo`，视频带 `videoResource[]` 的 `info,bizId`，目录带 `sizeInfo`。`info` 含 `resolution.width/height,duration,bitRate,frameRate,videoCodec,audioCodec,videoType,defaultResolution,resolutionName`。 |
| 原文件、点播 | `GET /openapi/v1/file/get_res_download_url?fileId=` → `signedURL,urlDuration`。`GET /openapi/v1/file/get_vod_download_url?fileId=&bizId=&requestId=` → `signedURL,urlDuration,speedupSignature,requestId`。首次点播省略 `requestId`，同一任务续播或取新链接时带回上一响应的值。 |

`fileType` 为 `0` 未知、`1` 图片、`2` 视频、`3` 音频、`4` 文档、`5` 压缩包、`6` 字幕、`7` 字体、`8` 安装包、`9` 种子、`10` 代码。`urlDuration` 单位为秒。`fileTypes` 数组的 query 序列化方式在引述文档中仍有缺口，首版可省略该筛选。使用签发的 URL 播放，签发结果有单独要求时按原样设置播放器头。 [光鸭文件与取流文档](https://github.com/guangyapan/agent-skills/blob/master/skills/guangyapan-open-api/references/business-api.md)

## 7. SMB 与 libmpv

**【Rex】**`Catalog` 保存 `serverUrl,userName,password,deviceId` 等字段。`SMBDriveFileProvider` 持有 `enumerationManager,endpointIdentity,sharesByDriveID,managersByShare`。Mach-O 导入了 `SMB2Manager.init(url:domain:credential:)` 和 `SMB2FileHandle` 的打开、`read`、`fstat`、`lseek`、`close`。`RexSMBIOContext` 字段为 `url,fileHandle,interrupt,closeHandler,pos,totalSize`。这为 SMB 文件句柄直读提供了静态证据。独立持久化的 `domain`、`guest` 表单字段和默认认证回退规则仍有缺口。 [Rex SMB 模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:74685) · [RexSMBIOContext 字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:8500)

**【移植】**SMB 配置使用 `host`、`port`（默认 445）、`share`、`rootPath`、`authMode`、`user?`、`domain?`、`secretRef?`。`authMode` 取 `system | password | guest`。密码存 Windows Credential Manager 或由 DPAPI 保护。浏览时连接、枚举共享、选择 `share/rootPath`，然后按句柄列目录和读元数据。默认端口可由 Windows SMB 重定向器访问 `\\host\share\path`。自定义 TCP 端口使用明示支持的 Windows 配置，或使用支持该端口的 SMB2/3 客户端库。Windows 11 24H2 的替代端口映射有系统和权限要求。访客访问受 SMB 签名和本机策略影响，应作为显式模式。 [Microsoft 替代 SMB 端口](https://learn.microsoft.com/en-us/windows-server/storage/file-server/smb-ports?tabs=powershell) · [Microsoft SMB 签名与访客](https://learn.microsoft.com/en-us/windows-server/storage/file-server/smb-security-hardening?view=o365-worldwide)

**【移植】**播放时解析 `smb://host[:port]/share/path`，逐段解码，使用规范化的 host、有效端口、share 和授权根路径匹配本机配置。凭据由匹配记录提供。找不到共享时给出需在本机添加的连接信息。将视频和同目录外挂字幕映射到同一个已授权的共享。libmpv 的接入可采用以下方式。 [Drivemby SMB 播放契约](https://drivemby.com/console/openapi.json) · [mpv 网络协议](https://mpv.io/manual/stable/#protocols)

| 播放方式 | Windows 实现 |
|---|---|
| UNC 直读 | 对已由 Windows 建立会话的共享，把 UNC 路径交给 `loadfile`。使用系统 SMB 认证及随机访问。 |
| libmpv 自定义流 | 用 `mpv_stream_cb_add_ro` 注册应用私有 scheme，将 `read,seek,size,close,cancel` 接到 Rust SMB 文件句柄。与 Rex 的文件句柄模型最接近。 |
| `smb://` | 仅在打包的 FFmpeg/libmpv 确认支持 SMB，并验证认证和 seek 后启用。 |
| 回环 HTTP 代理 | 只监听 `127.0.0.1`，用随机短期句柄映射已授权文件。实现 `GET/HEAD`、单段 `Range`、`206 Content-Range`、`416`、正确的 `Content-Length` 和取消。Rust 按 byte offset 访问 SMB。适合统一视频与字幕输入，并兼容未编译 SMB 的 libmpv。 |

播放器头通过每个媒体加载的 `http-header-fields`、`user-agent`、`referrer` 等选项传递。不同源切换时替换对应选项。使用 SMB 回环代理时，应用只给播放器回环 URL 和短期句柄。 [libmpv 流回调接口](https://github.com/mpv-player/mpv/blob/master/include/mpv/stream_cb.h) · [mpv 请求头选项](https://mpv.io/manual/stable/)

## 8. 本地持久化与 Rust／TypeScript 对接

| 模型 | Rex 已见字段与 Windows 存储边界 |
|---|---|
| 媒体与目录 | `MediaSummary` 有 `id,kind,name,posterPath,backdropPath,logoPath,releaseYear,seriesID,seasonNumber,episodeNumber,tmdbID,imdbID,traktID,episodeIMDbID,mediaServerPlaybackHint,resumePosition,resumeProgress,duration,lastPlayedAt,isPlayed`。`DriveEntry` 有 `id,driveID,libraryID,parentFileID,path,name,type,fileSize,fileHash,fileModifiedAt,thumbnail,sourceID,season,episode,isScraped`，`type=file / folder`。服务端身份按 `(libraryId,itemId)` 保存，与 TMDB 作品身份分开。`EpisodeKey.Kind=movie / regular / dated / special`。 |
| 资源库配置 | `CatalogRecord` 有 `id,owner,name,sourceType,clientType,deviceID,serverURL,latestServerURL,userName,credentialsJSON,credentialsModifiedAt,backupServerURLsJSON,skipPathsJSON,driveMode,preferOriginalSTRMVideoPath,modifiedAt,deletedAt`。`Catalogs/catalogs.json` 字符串已见。Windows 可用 SQLite 保存配置与凭据引用，具体密码和 token 进凭据库。 |
| Agent 绑定 | `DrivembyLink` 为 `kind,agentID,agentToken,accountEmail,bindings,ownerAccountID,createdAt,scrapeFolders`。`Binding` 为 `agentToken,email`，`scrapeFolders[]` 元素为 `driveID,path`。本地标签 `drivemby-link/v2`，兼容 v1。`SyncState` 为 `scrapeFolders,signatures,lastSync,lastSnapshot,failures,lastFailure,retryAfter,snapshotRequested`。`agentID` 是本地 Swift 拼写，`agentId` 是兑换 JSON 拼写。 |
| 续播与播放事件 | `PlaybackProgressRecord` 为 `id,owner,mediaKey,episodeKind,season,episode,fileID,position,duration,progressUnit,effectiveAt,timeSource,recordID,changeTag,modifiedAt,deletedAt,createdAt`。`WatchEventRecord` 另有 `sessionID,deviceID,libraryID,startedAt,endedAt,startPosition,endPosition,speed,watchedSeconds,completed,snapshotJSON,metricsJSON`。前者是播放位置的投影，后者保留每次播放的事件记录。 |
| 音轨与字幕 | `PlaybackTrackSelectionRecord` 为 `resourceID,audioTrackID,subtitleTrackID,secondarySubtitleTrackID,modifiedAt`。作品偏好另存 `audioLanguage,subtitleLanguage,subtitleDelay,subtitleTranslateY,subtitleImageScale,speed,scale,autoSkipIntro,autoSkipCredits,skipPartModeOverride,skipIntroModeOverride,skipCreditsModeOverride,skipClipsModeOverride,updatedAt`。换源后按轨道语言/名称重匹配，单个资源的 mpv track ID 只在该资源作用域内使用。 |
| 跳过片头片尾 | `SkipSegmentRecord` 为 `id,owner,mediaKey,season,kind,anchor,start,end,title,recordID,changeTag,modifiedAt,deletedAt,createdAt`。持久化 `kind=intro / credits / clips`，`anchor=absolute / fromEnd`。播放器内部 `kind=intro / credits / recap / preview / custom`。输入可取手工记录、服务器 `Chapters[].StartPositionTicks/MarkerType`、IntroDB、TheIntroDB 或 PublicMetaDB。`https://publicmetadb.com/api/external/skips` 为样本中可见地址。 |

**【移植】**数据库可用 `catalogs`、`agent_bindings`、`agent_nodes`、`media_items`、`user_media_state`、`playback_events`、`track_selections`、`skip_segments`。将播放秒数或 ticks 的单位固定在字段名或序列化类型中。`fromEnd` 段按每个资源的实际总时长解析，校验 `0 ≤ start < end ≤ duration`。签发 URL、票据和 Authorization 头只存于当次播放上下文。Rex 的完整数据库表、迁移顺序及两套跳过枚举之间的映射仍有缺口，以上为可独立实现的持久化方案。 [Rex 字段索引](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json) · [Rex 跳过片段与数据来源](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:122)

```ts
type SourceKind = "baiduyun" | "pan115" | "guangyapan" | "smb";

type PlaybackTarget =
  | { kind: "http"; url: string; headers: Record<string, string>; expiresAt?: string }
  | { kind: "smb"; connectionId: string; share: string; path: string };

interface ResolvedPlayback {
  libraryId: string;
  itemId: string;
  mediaSourceId?: string;
  playSessionId?: string;
  target: PlaybackTarget;
}
```

Rust 持有 `DrivembyMediaClient`、`DrivembyAgentClient`、各原生 `DriveProvider`、凭据库及 libmpv。TypeScript 消费目录、海报墙、进度和授权状态。验收应覆盖四条完整路径：百度和光鸭经 Drivemby 从片库条目播到 CDN，115 原生扫码后从目录播原文件，SMB 从上报到海报墙再通过本机共享拖动播放及加载外挂字幕。再验证独立待看与收藏、两个设备的续播、失效取链、快照中断、共享未配置和限流恢复。**尚未完成的是线上联调**，尤其是 Rex 私有凭据刷新、Drivemby DAV 文件浏览与匹配、演职员实际覆盖范围，以及各 Windows SMB/libmpv 构建的兼容性。