// Typed bridge to the Rust host. In a plain browser (vite dev without Tauri)
// every call rejects with a descriptive error so the UI can fall back gracefully.

export interface Artist { name: string; id?: string }
export interface MediaItem {
  id: string; source: 'local' | 'netease' | 'bilibili'; kind: 'audio' | 'video';
  title: string; subtitle: string; artists?: Artist[]; album?: string | null;
  coverUrl?: string | null; durationMs: number; badges: string[];
  nativeId?: string | null; cid?: number | null; aid?: number | null; webUrl?: string | null; localPath?: string | null;
  /** Present only for Bilibili PGC bangumi episodes (played via the pgc playurl endpoint). */
  bangumiEpId?: number | null; bangumiSeasonId?: number | null;
}
export interface Track {
  id: string; title: string; artist: string; album: string; albumArtist: string; genre: string;
  year?: number | null; trackNo?: number | null; durationMs: number; format: string;
  sampleRate: number; bitrate: number; bitDepth: number; filePath: string; fileSize: number;
  cover?: string | null; addedAt: number; playCount: number; lastPlayedAt?: number | null;
}
export interface VideoItem { id: string; title: string; filePath: string; fileSize: number; durationMs: number; format: string; addedAt: number; playCount: number; lastPlayedAt?: number | null }
/** A persisted listening snapshot; counted=false is reserved for non-play checkpoints. */
export interface ListeningEntry { id: number; itemId: string; title: string; subtitle: string; album?: string | null; coverUrl?: string | null; source: 'local' | 'netease' | 'bilibili'; kind: 'audio' | 'video'; durationMs: number; positionMs: number; playedAt: number; counted: boolean }
export interface AlbumSummary { name: string; artist: string; cover?: string | null; year?: number | null; trackCount: number; durationMs: number }
export interface ArtistSummary { name: string; trackCount: number; albumCount: number; cover?: string | null }
export interface Playlist { id: string; name: string; description: string; cover?: string | null; createdAt: number; updatedAt: number; trackCount: number }
export interface PlayEntry { trackId: string; title: string; itemJson: string; addedAt: number; position: number }
export interface ScanReport { audioAdded: number; videoAdded: number; removed: number; skipped: number }
export interface DefaultPlayerStatus {
  supported: boolean; platform: string; exe: string; registered: boolean; pointsToCurrent: boolean;
  audioExts: string[]; videoExts: string[]; audioTotal: number; videoTotal: number;
  defaultAudioCount: number; defaultVideoCount: number; registeredApps: boolean; needsUserConfirm?: boolean; pendingConfirm?: boolean; pendingAudioExts?: string[]; pendingVideoExts?: string[]; allDefault?: boolean; message: string;
}
export interface OpenedMedia { tracks: Track[]; videos: VideoItem[] }
export interface AudioStatus { state: 'idle' | 'loading' | 'playing' | 'paused' | 'stopped' | 'ended' | 'error'; positionMs: number; durationMs: number; volume: number; trackId?: string | null }
export interface LyricWord { startMs: number; endMs: number; text: string }
export interface LyricLine { startMs: number; endMs?: number | null; text: string; translation?: string | null; romanization?: string | null; words: LyricWord[]; /** True when `words` were spread across characters from line timestamps (LRC) rather than real YRC word timings. */ wordsEstimated?: boolean }
export interface Lyrics { synced: boolean; lines: LyricLine[]; raw?: string | null; provider?: string | null; instrumental: boolean }
export interface ResolvedAudio { item: MediaItem; url: string; headers: [string, string][]; quality: string; trial: boolean; restricted: boolean; reason?: string | null }
export interface NeteaseAccount { uid: number; nickname: string; avatarUrl: string; vipType: number }
export interface ChartPreview { name: string; artist: string }
export interface PlaylistInfo { id: number; name: string; coverUrl: string; description: string; trackCount: number; playCount: number; creator: string; updateFrequency: string; specialType?: number; ownerId?: number; subscribed?: boolean | null; topTracks?: ChartPreview[] }
export interface NeComment { id: string; user: string; avatar: string; content: string; likedCount: number; timeMs: number; repliedUser?: string | null; repliedCount?: number; location?: string; beReplied?: string | null; liked?: boolean }
export interface CloudSong { item: MediaItem; songId: number; fileName: string; fileSize: number; level?: string; addedAt?: number }
export interface BiliNav { loggedIn: boolean; uname: string; mid: number; face: string; level: number }
export interface StreamInfo { url: string; backupUrls: string[]; codecs: string; codecid: number; mimeType: string; width: number; height: number; bandwidth: number; id: number; frameRate: string }
export interface BiliServedTierInfo { qn: number; label: string; width: number; height: number; bandwidth: number; frameRate: string }
export interface PlayInfo { quality: number; acceptQuality: number[]; acceptDesc: string[]; videos: StreamInfo[]; audios: StreamInfo[]; progressive: StreamInfo[]; /** All distinct DASH tiers delivered in the raw response before manual/cap narrowing. */ servedTiers?: BiliServedTierInfo[] }
export interface Danmaku { timeMs: number; mode: number; color: number; fontSize: number; text: string }
export interface QualityOption { qn: number; label: string; sizeMb: string; mime: string }
export interface BangumiEpisode { seasonId: number; episodeId: number; title: string; pubIndex: string; pubTime: string; pubTs: number; cover: string; squareCover: string; delay: number; delayReason: string; plays: string; follows: string }
export interface BangumiDay { date: string; dateTs: number; dayOfWeek: number; isToday: boolean; episodes: BangumiEpisode[] }
export interface BangumiIndexItem { seasonId: number; mediaId: number; title: string; subtitle: string; cover: string; indexShow: string; badge: string; score: string; order: string; seasonType: number }
export interface BangumiIndexPage { items: BangumiIndexItem[]; page: number; pageSize: number; total: number; hasNext: boolean }
export interface BangumiEpisodeDetail { id: number; aid: number; bvid: string; cid: number; title: string; longTitle: string; durationMs: number; cover: string; pubTime: number; badge: string; showTitle: string }
export interface BangumiDetail { seasonId: number; title: string; cover: string; evaluate: string; ratingScore: number; ratingCount: number; areas: string[]; styles: string[]; newEp: string; publish: string; views: number; followText: string; episodes: BangumiEpisodeDetail[] }
export interface SubtitleInfo { lan: string; lanDoc: string; url: string }
export interface VideoDetail { item: MediaItem; aid: number; desc: string; pages: { cid: number; page: number; title: string; durationMs: number }[] }
export interface QrSession { key: string; url: string }
export interface QrStatus { code: number; message: string; loggedIn: boolean; account?: NeteaseAccount | null }
export interface BiliQr { url: string; key: string }
export interface BiliQrPoll { code: number; message: string; loggedIn: boolean }
export interface AppInfo { version: string; dataDir: string; platform: string; arch: string; prefs: Record<string, unknown> }
export type DownloadLyricsStatus = 'saved' | 'none' | 'failed'
export interface SavedDownload { path: string; lyricsStatus: DownloadLyricsStatus; lyricsWarning?: string | null }
export interface DownloadProgress { done: number; total: number; name: string; status: 'downloading' | 'ok' | 'failed'; lyricsStatus?: DownloadLyricsStatus; lyricsWarning?: string | null; runId?: number }
export interface DownloadFailure { songId: number; name: string; error: string }
export interface BatchDownloadResult { ok: number; failed: DownloadFailure[]; paths: string[]; cancelled?: boolean; total?: number; processed: number; lyricsSaved: number; lyricsNone: number; lyricsFailed: number; lyricsWarnings: { name: string; error: string }[] }

// ── v0.2: comments / social / desktop extras / EQ ───────────────────────
export interface NeCommentPage { hot: NeComment[]; comments: NeComment[]; total: number; more: boolean; moreHot: boolean; cursor: string }
export interface BiliReply { id: number; user: string; avatar: string; content: string; liked: number; likedSelf: boolean; timeMs: number; location: string; replies: number; isUp: boolean; /** Optional https picture attachments from the comment (`content.pictures[]`). */ pictures?: string[] }
export interface BiliCommentPage { hot: BiliReply[]; replies: BiliReply[]; total: number; more: boolean; cursor: string }
export interface BiliSearchPage { items: MediaItem[]; page: number; pageSize: number; total: number; totalPages: number; nextPage: number | null }
export interface BiliFavoriteItemsPage { items: MediaItem[]; page: number; pageSize: number; hasMore: boolean; total: number; nextPage: number | null }
export interface BiliPopularPage { items: MediaItem[]; page: number; pageSize: number; noMore: boolean; nextPage: number | null }
export interface BiliViewPoint { kind: number; fromSec: number; toSec: number; content: string; imgUrl: string }
export interface BiliUserVideosPage { items: MediaItem[]; page: number; pageSize: number; total: number; totalPages: number; nextPage: number | null }
export interface FavFolder { id: number; title: string; mediaCount: number }
export interface UserSummary { mid: number; uname: string; face: string; sign: string }
export interface UpdateInfo { current: string; latest?: string; hasUpdate?: boolean; url?: string; assetUrl?: string; assetName?: string | null; assetSize?: number | null; notes?: string; publishedAt?: string; source?: string; error?: string; checkedAt?: number; cached?: boolean }
export interface UpdateDownloadStatus { active: boolean; done: boolean; cancelled: boolean; downloaded: number; total: number; percent: number; path?: string | null; fileName: string; error?: string | null }
export interface EqState { freqs: number[]; gains: number[]; preamp: number; enabled: boolean }
export interface MpvState { available: boolean; active: boolean; positionMs: number; durationMs: number; paused: boolean; ended: boolean; hwdec: string; vo: string; videoW: number; videoH: number; fps: number; droppedFrames: number; voDroppedFrames?: number; displaySyncActive?: boolean; displayFps?: number; subtitle: string; tracks: { id: number; kind: string; title: string; lang: string; selected: boolean; external: boolean; codec: string }[]; loadSeq?: number; fileLoaded?: boolean; audioReady?: boolean }
export const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

async function core(): Promise<typeof import('@tauri-apps/api/core')> { return import('@tauri-apps/api/core') }

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) throw new Error('WPlayer 桌面端未连接（当前为浏览器预览模式）')
  const { invoke: inv } = await core()
  try { return await inv<T>(cmd, args) } catch (e) { throw new Error(typeof e === 'string' ? e : (e as Error)?.message ?? String(e)) }
}

export const api = {
  ping: () => invoke<string>('ping'),
  appInfo: () => invoke<AppInfo>('app_info'),
  savePrefs: (prefs: Record<string, unknown>) => invoke<void>('save_prefs', { prefs }),
  openExternal: (url: string) => invoke<void>('open_external', { url }),
  fetchCover: (url: string, referer?: string) => invoke<string>('fetch_cover', { url, referer }),
  proxyUrl: (url: string, referer?: string, backups?: string[]) => invoke<string>('proxy_url', { url, referer, backups }),

  // local
  tracks: () => invoke<Track[]>('library_tracks'),
  embeddedLyrics: (id: string) => invoke<Lyrics | null>('library_embedded_lyrics', { id }),
  videos: () => invoke<VideoItem[]>('library_videos'),
  albums: () => invoke<AlbumSummary[]>('library_albums'),
  artists: () => invoke<ArtistSummary[]>('library_artists'),
  scan: (folders: string[]) => invoke<ScanReport>('library_scan', { folders }),
  scanConfigured: () => invoke<ScanReport>('library_scan_configured'),
  markPlayed: (id: string, kind: 'audio' | 'video') => invoke<void>('library_mark_played', { id, kind }),
  historyNotePlayback: (item: MediaItem) => invoke<void>('history_note_playback', { item }),
  historyNoteVideo: (id: string, loadSeq: number) => invoke<boolean>('history_note_video', { id, loadSeq }),
  listeningHistory: (limit = 200) => invoke<ListeningEntry[]>('listening_history', { limit }),
  listeningClear: () => invoke<number>('listening_clear'),
  setVideoDuration: (id: string, durationMs: number) => invoke<void>('library_set_video_duration', { id, durationMs }),

  // playlists
  playlists: () => invoke<Playlist[]>('playlists'),
  playlistCreate: (name: string) => invoke<Playlist>('playlist_create', { name }),
  playlistDelete: (id: string) => invoke<void>('playlist_delete', { id }),
  playlistItems: (id: string) => invoke<PlayEntry[]>('playlist_items', { id }),
  playlistAdd: (id: string, item: MediaItem) => invoke<void>('playlist_add', { id, item }),
  playlistRemove: (id: string, position: number) => invoke<void>('playlist_remove', { id, position }),
  playlistReorder: (id: string, from: number, to: number) => invoke<void>('playlist_reorder', { id, from, to }),
  playlistRename: (id: string, name: string) => invoke<void>('playlist_rename', { id, name }),

  // audio engine
  audioLoad: (path: string, trackId: string, autoplay: boolean, startMs: number, durationMs?: number) => invoke<void>('audio_load', { path, trackId, autoplay, startMs, durationMs }),
  audioLoadUrl: (url: string, trackId: string, autoplay: boolean, startMs: number, durationMs?: number, ext = 'mp3', cacheKey?: string) => invoke<string>('audio_load_url', { url, trackId, autoplay, startMs, durationMs, ext, cacheKey: cacheKey ?? null }),
  /** Look up a cached track; omit `ext` to accept any known container (mp3/flac/ogg/wav/m4a). */
  audioCacheGet: (trackId: string, ext?: string, cacheKey?: string) => invoke<string | null>('audio_cache_get', { trackId, ext: ext ?? null, cacheKey: cacheKey ?? null }),
  audioCacheClear: () => invoke<number>('audio_cache_clear'),
  audioCacheEnsure: (url: string, trackId: string, ext = 'mp3', cacheKey?: string) => invoke<string>('audio_cache_ensure', { url, trackId, ext, cacheKey: cacheKey ?? null }),
  audioPlay: () => invoke<void>('audio_play'),
  audioPause: () => invoke<void>('audio_pause'),
  audioToggle: () => invoke<void>('audio_toggle'),
  audioStop: () => invoke<void>('audio_stop'),
  audioSeek: (ms: number) => invoke<void>('audio_seek', { ms }),
  audioSetVolume: (volume: number) => invoke<void>('audio_set_volume', { volume }),
  audioStatus: () => invoke<AudioStatus>('audio_status'),
  audioSpectrum: () => invoke<number[]>('audio_spectrum'),

  // native libmpv video engine
  mpvAvailable: () => invoke<boolean>('mpv_available'),
  mpvOpen: (url: string, startMs = 0, paused = false, audioOnly = false, title = '') => invoke<MpvState>('mpv_open', { url, startMs, paused, audioOnly, title }),
  mpvState: () => invoke<MpvState>('mpv_state'),
  mpvSetPause: (paused: boolean) => invoke<void>('mpv_set_pause', { paused }),
  mpvSeek: (ms: number) => invoke<void>('mpv_seek', { ms }),
  mpvSetBounds: (x: number, y: number, w: number, h: number, visible: boolean) => invoke<void>('mpv_set_bounds', { x, y, w, h, visible }),
  mpvSetVolume: (volume: number) => invoke<void>('mpv_set_volume', { volume }),
  mpvSetRate: (rate: number) => invoke<void>('mpv_set_rate', { rate }),
  mpvSetSubVisibility: (on: boolean) => invoke<void>('mpv_set_sub_visibility', { on }),
  mpvAddSubtitle: (path: string) => invoke<void>('mpv_add_subtitle', { path }),
  mpvAudioAdd: (url: string) => invoke<void>('mpv_audio_add', { url }),
  mpvLoadDanmaku: (ass: string, seq?: number) => invoke<void>('mpv_load_danmaku', { ass, seq: seq ?? null }),
  mpvLoadSubtitle: (ass: string | null) => invoke<void>('mpv_load_subtitle', { ass }),
  mpvSetOption: (name: string, value: string) => invoke<void>('mpv_set_option', { name, value }),
  mpvSetHwdec: (mode: string) => invoke<void>('mpv_set_hwdec', { mode }),
  mpvGetHwdec: () => invoke<string>('mpv_get_hwdec'),
  mpvSetVideoSync: (mode: string) => invoke<void>('mpv_set_video_sync', { mode }),
  mpvGetVideoSync: () => invoke<string>('mpv_get_video_sync'),
  mpvDiag: () => invoke<import('@/lib/mpvDiagnostics').MpvDiagInfo>('mpv_diag'),
  mpvStop: () => invoke<void>('mpv_stop'),
  mpvSnapshot: () => invoke<string>('mpv_snapshot'),
  // netease
  neSearch: (keywords: string, limit = 30, offset = 0) => invoke<MediaItem[]>('ne_search', { keywords, limit, offset }),
  neHotSearch: () => invoke<string[]>('ne_hot_search'),
  neSimilarSongs: (songId: number, limit = 10, offset = 0) => invoke<MediaItem[]>('ne_similar_songs', { id: songId, limit, offset }),
  neSongUrl: (id: number, quality = 'exhigh') => invoke<ResolvedAudio>('ne_song_url', { id, quality }),
  neLyric: (id: number) => invoke<Lyrics>('ne_lyric', { id }),
  neToplist: () => invoke<PlaylistInfo[]>('ne_toplist'),
  nePlaylist: (id: number) => invoke<[PlaylistInfo, MediaItem[]]>('ne_playlist', { id }),
  neRecommended: () => invoke<PlaylistInfo[]>('ne_recommended'),
  neRecommendSongs: () => invoke<MediaItem[]>('ne_recommend_songs'),
  neAccount: () => invoke<NeteaseAccount | null>('ne_account'),
  neQrKey: () => invoke<QrSession>('ne_qr_key'),
  neQrCheck: (key: string) => invoke<QrStatus>('ne_qr_check', { key }),
  neLoginPhone: (phone: string, password: string, countrycode = '86') => invoke<NeteaseAccount>('ne_login_phone', { phone, password, countrycode }),
  neImportCookie: (cookie: string) => invoke<NeteaseAccount>('ne_import_cookie', { cookie }),
  neLogout: () => invoke<void>('ne_logout'),
  neLike: (id: number, like: boolean) => invoke<void>('ne_like', { id, like }),
  neLikelist: (uid: number) => invoke<number[]>('ne_likelist', { uid }),
  neComments: (id: number, limit = 30, offset = 0) => invoke<NeComment[]>('ne_comments', { id, limit, offset }),
  neCloudDrive: (limit = 50, offset = 0) => invoke<CloudSong[]>('ne_cloud_drive', { limit, offset }),
  neIntelligence: (songId: number, playlistId = 0) => invoke<MediaItem[]>('ne_intelligence', { songId, playlistId }),
  neCloudAll: () => invoke<CloudSong[]>('ne_cloud_all'),
  neUserDetail: (uid: number) => invoke<Record<string, any>>('ne_user_detail', { uid }),
  neLikedSongs: (uid: number) => invoke<MediaItem[]>('ne_liked_songs', { uid }),
  neDownload: (songId: number, quality = 'exhigh', name?: string) => invoke<SavedDownload>('ne_download', { songId, quality, name }),
  neDownloadDirGet: () => invoke<string>('ne_download_dir_get'),
  neDownloadDirSet: (dir: string) => invoke<string>('ne_download_dir_set', { dir }),
  neDownloadPickDir: () => invoke<string>('ne_download_pick_dir'),
  neDownloadCancel: () => invoke<void>('ne_download_cancel'),
  neDownloadBatch: (items: { songId: number; name?: string }[], quality = 'exhigh', runId?: number) => invoke<BatchDownloadResult>('ne_download_batch', { request: { items, quality, runId } }),
  neUserPlaylists: (uid: number, limit = 50, offset = 0) => invoke<PlaylistInfo[]>('ne_user_playlists', { uid, limit, offset }),
  neCommentsPage: (id: number, limit = 20, offset = 0) => invoke<NeCommentPage>('ne_comments_page', { id, limit, offset }),
  neCommentsLatest: (id: number, limit = 20, offset = 0) => invoke<NeCommentPage>('ne_comments_latest', { id, limit, offset }),
  neCommentLike: (songId: number, commentId: string, like: boolean) => invoke<void>('ne_comment_like', { songId, commentId, like }),

  // bilibili
  biliPopular: (limit = 24) => invoke<MediaItem[]>('bili_popular', { limit }),
  biliPopularPage: (page = 1, limit = 24) => invoke<BiliPopularPage>('bili_popular_page', { page, limit }),
  biliRanking: (limit = 24) => invoke<MediaItem[]>('bili_ranking', { limit }),
  biliRankingFor: (rid = 0, limit = 24) => invoke<MediaItem[]>('bili_ranking_for', { rid, limit }),
  biliSearch: (keyword: string, limit = 24, page = 1) => invoke<MediaItem[]>('bili_search', { keyword, limit, page }),
  biliSearchFiltered: (keyword: string, limit = 24, page = 1, order = '', duration = 0) => invoke<MediaItem[]>('bili_search_filtered', { keyword, limit, page, order, duration }),
  biliSearchPage: (keyword: string, limit = 24, page = 1, order = '', duration = 0) => invoke<BiliSearchPage>('bili_search_page', { keyword, limit, page, order, duration }),
  biliFollow: (mid: number, follow: boolean) => invoke<void>('bili_follow', { mid, follow }),
  biliCoin: (aid: number, multiply = 1, alsoLike = false) => invoke<void>('bili_coin', { aid, multiply, alsoLike }),
  biliUserVideos: (mid: number, page = 1) => invoke<MediaItem[]>('bili_user_videos', { mid, page }),
  biliUserVideosPage: (mid: number, page = 1) => invoke<BiliUserVideosPage>('bili_user_videos_page', { mid, page }),
  biliView: (bvid: string) => invoke<VideoDetail>('bili_view', { bvid }),
  biliPlayurl: (bvid: string, cid: number, qn = 80, progressive = false) => invoke<PlayInfo>('bili_playurl', { bvid, cid, qn, progressive }),
  biliQualities: (bvid: string, cid: number, preferred = 64) => invoke<QualityOption[]>('bili_qualities', { bvid, cid, preferred }),
  biliQualitiesFull: (bvid: string, cid: number, preferred = 80) => invoke<QualityOption[]>('bili_qualities_full', { bvid, cid, preferred }),
  biliPlayurlCapped: (bvid: string, cid: number, qn = 127, cap = 0) => invoke<PlayInfo>('bili_playurl_capped', { bvid, cid, qn, cap }),
  biliBangumiTimeline: () => invoke<BangumiDay[]>('bili_bangumi_timeline'),
  biliBangumiIndex: (seasonType: number, page = 1, pagesize = 20, order = 2) => invoke<BangumiIndexPage>('bili_bangumi_index', { seasonType, page, pagesize, order }),
  biliBangumiDetail: (seasonId: number) => invoke<BangumiDetail>('bili_bangumi_detail', { seasonId }),
  biliBangumiPlayurl: (epId: number, qn = 80, cap = 0) => invoke<PlayInfo>('bili_bangumi_playurl', { epId, qn, cap }),
  biliBangumiQualities: (epId: number, preferred = 80) => invoke<QualityOption[]>('bili_bangumi_qualities', { epId, preferred }),
  biliRcmd: (limit = 24) => invoke<MediaItem[]>('bili_rcmd', { limit }),
  biliDanmaku: (cid: number, durationMs = 0) => invoke<Danmaku[]>('bili_danmaku', { cid, durationMs }),
  biliSubtitles: (bvid: string, cid: number, aid: number) => invoke<SubtitleInfo[]>('bili_subtitles', { bvid, cid, aid }),
  biliSubtitle: (url: string) => invoke<Lyrics>('bili_subtitle', { url }),
  biliViewPoints: (bvid: string, cid: number, aid: number) => invoke<BiliViewPoint[]>('bili_view_points', { bvid, cid, aid }),
  biliNav: () => invoke<BiliNav>('bili_nav'),
  biliQrGenerate: () => invoke<BiliQr>('bili_qr_generate'),
  biliQrPoll: (key: string) => invoke<BiliQrPoll>('bili_qr_poll', { key }),
  biliLogout: () => invoke<void>('bili_logout'),  biliRelated: (bvid: string) => invoke<MediaItem[]>('bili_related', { bvid }),
  biliComments: (aid: number, mode = 3, next = 0) => invoke<BiliCommentPage>('bili_comments', { aid, mode, next }),
  biliReplies: (aid: number, root: number, next = 1) => invoke<BiliCommentPage>('bili_replies', { aid, root, next }),
  biliCommentAction: (action: string, oid: number, rpid: number, message?: string) => invoke<Record<string, unknown>>('bili_comment_action', { action, oid, rpid, message }),
  biliArchiveFavorite: (aid: number) => invoke<boolean>('bili_archive_favorite', { aid }),
  biliArchiveLike: (aid: number) => invoke<boolean>('bili_archive_like', { aid }),
  biliArchiveLikeSet: (aid: number, like: boolean) => invoke<void>('bili_archive_like_set', { aid, like }),
  biliFavoriteFolders: (rid: number, rtype = 2) => invoke<FavFolder[]>('bili_favorite_folders', { rid, rtype }),
  biliFavoriteDeal: (rid: number, add: boolean, folderIds: number[]) => invoke<void>('bili_favorite_deal', { rid, add, folderIds }),
  biliFavoriteFolderCreate: (title: string, description = '', isPrivate = false) => invoke<FavFolder>('bili_favorite_folder_create', { title, description, private: isPrivate }),
  biliFavoriteFolderDelete: (folderId: number) => invoke<void>('bili_favorite_folder_delete', { folderId }),
  biliFavoriteFolderItems: (folderId: number, page = 1, limit = 24) => invoke<MediaItem[]>('bili_favorite_folder_items', { folderId, page, limit }),
  biliFavoriteFolderItemsPage: (folderId: number, page = 1, limit = 20) => invoke<BiliFavoriteItemsPage>('bili_favorite_folder_items_page', { folderId, page, limit }),
  biliFolderHasArchive: (mid: number, folderId: number, aid: number) => invoke<boolean>('bili_folder_has_archive', { mid, folderId, aid }),
  biliWatchLaterToggle: (aid: number, remove = false) => invoke<void>('bili_watch_later_toggle', { aid, remove }),
  biliIsInLater: (aid: number) => invoke<boolean>('bili_is_in_later', { aid }),
  biliFollowing: (mid: number) => invoke<UserSummary[]>('bili_following', { mid }),
  biliHistory: (cursor = 0) => invoke<MediaItem[]>('bili_history', { cursor }),
  biliLater: () => invoke<MediaItem[]>('bili_later'),
  biliTags: (bvid: string) => invoke<string[]>('bili_related_tags', { bvid }),
  biliDynamic: () => invoke<MediaItem[]>('bili_dynamic'),
  biliVideoShot: (url: string) => invoke<string>('bili_video_shot', { url }),
  // desktop extras
  checkUpdate: () => invoke<UpdateInfo>('check_update'),
  updateDownloadStart: (args: { url: string; assetName?: string | null; assetSize?: number | null }) => invoke<UpdateDownloadStatus>('updater_download_start', { args }),
  updateDownloadStatus: () => invoke<UpdateDownloadStatus>('updater_download_status'),
  updateDownloadCancel: () => invoke<void>('updater_download_cancel'),
  updateOpenDownloaded: (reveal = false) => invoke<void>('updater_open_downloaded', { reveal }),
  lyricsWindowSet: (open: boolean) => invoke<void>('lyrics_window_set', { open }),
  lyricsWindowState: () => invoke<boolean>('lyrics_window_state'),
  lyricsWindowDrag: () => invoke<void>('lyrics_window_drag'),
  lyricsWindowPassthrough: (passthrough: boolean) => invoke<void>('lyrics_window_set_passthrough', { passthrough }),
  lyricsWindowSetLocked: (locked: boolean) => invoke<void>('lyrics_window_set_locked', { locked }),
  lyricsWindowGetLocked: () => invoke<boolean>('lyrics_window_get_locked'),
  lyricsWindowSaveState: (state: Record<string, unknown>) => invoke<void>('lyrics_window_save_state', { state }),
  lyricsWindowReadState: () => invoke<Record<string, unknown>>('lyrics_window_read_state'),
  lyricsBroadcast: (payload: Record<string, unknown>) => invoke<void>('lyrics_broadcast', { payload }),
  audioCacheSetDir: (dir: string) => invoke<string>('audio_cache_set_dir', { dir }),
  audioCacheGetDir: () => invoke<string>('audio_cache_get_dir'),
  pickFolder: () => invoke<string>('pick_folder'),
  traySetTitle: (title: string) => invoke<void>('tray_set_title', { title }),
  eqGet: () => invoke<EqState>('eq_get'),
  eqSet: (gains: number[], preamp: number, enabled: boolean) => invoke<EqState>('eq_set', { gains, preamp, enabled }),
  // default media player
  defaultPlayerStatus: () => invoke<DefaultPlayerStatus>('default_player_status'),
  defaultPlayerRegister: () => invoke<DefaultPlayerStatus>('default_player_register'),
  defaultPlayerUnregister: () => invoke<DefaultPlayerStatus>('default_player_unregister'),
  defaultPlayerSetDefault: () => invoke<DefaultPlayerStatus>('default_player_set_default'),
  defaultPlayerOpenSettings: () => invoke<void>('default_player_open_settings'),
  takeOpenFiles: () => invoke<string[]>('default_player_take_open_files'),
  importMediaFiles: (paths: string[]) => invoke<OpenedMedia>('library_import_files', { paths }),
}

export async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (!isTauri()) return () => {}
  const { listen: l } = await import('@tauri-apps/api/event')
  return l<T>(event, (e) => handler(e.payload))
}

export async function pickFolders(): Promise<string[]> {
  if (!isTauri()) return []
  const { open } = await import('@tauri-apps/plugin-dialog')
  const r = await open({ directory: true, multiple: true, title: '选择音乐 / 视频文件夹' })
  if (!r) return []
  return Array.isArray(r) ? r : [r]
}

export async function pickFiles(exts: string[]): Promise<string[]> {
  if (!isTauri()) return []
  const { open } = await import('@tauri-apps/plugin-dialog')
  const r = await open({ multiple: true, title: '选择文件', filters: [{ name: '媒体文件', extensions: exts }] })
  if (!r) return []
  return Array.isArray(r) ? r : [r]
}
