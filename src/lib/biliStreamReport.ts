/**
 * Honest diagnostics for what Bilibili actually delivered for the current playback.
 *
 * `accept_quality` is the tariff ladder advertised for an archive, not a promise that this
 * session can open every tier. Only ids present in `dash.video` are streams we can actually play.
 * These helpers keep those two facts separate and explain why the effective quality may be lower
 * (local cap, manual choice, or server-side session/entitlement restrictions).
 */
export interface BiliQualityTierLike { qn: number; label: string }
/** Accepts both the backend servedTiers snapshot (`qn`) and playurl video streams (`id`). */
export interface BiliStreamLike { qn?: number; id?: number; width: number; height: number; bandwidth: number; frameRate?: string; codecs?: string }

export interface BiliServedTier { qn: number; label: string; width: number; height: number; bandwidth: number; frameRate: string }

export interface BiliStreamDiag {
  requestedQn: number
  capQn: number
  advertised: number[]
  advertisedLabels: string[]
  /** Distinct tiers contained in this playurl response, highest first. Empty for progressive-only responses. */
  served: BiliServedTier[]
  servedMaxQn: number
  /** Tiers the archive advertises above the highest one delivered. */
  higherAdvertised: number[]
  /** Whether the full raw ladder is known (servedTiers snapshot) or only the narrowed videos list. */
  servedComplete: boolean
  playedQn: number
  playedLabel: string
  playedWidth: number
  playedHeight: number
  playedFrameRate: string
  playedCodecs: string
  progressiveOnly: boolean
  loggedIn: boolean | null
}

export interface BiliStreamDiagInput {
  requestedQn: number
  capQn: number
  advertised: number[]
  acceptDesc: string[]
  /** Raw distinct tiers from the backend snapshot; when omitted the already-narrowed `videos` are used. */
  servedTiers?: BiliStreamLike[]
  /** The stream actually handed to the engine (after cap/manual selection). */
  played: BiliStreamLike | null
  playedQn?: number
  hasProgressive?: boolean
  loggedIn?: boolean | null
}

const TIER_LABELS: Record<number, string> = {
  6: '极速 240P', 16: '流畅 360P', 32: '清晰 480P', 64: '高清 720P', 74: '高清 720P60', 80: '高清 1080P',
  112: '高清 1080P+', 116: '高清 1080P60', 120: '超清 4K', 125: '真彩 HDR', 126: '杜比视界', 127: '超高清 8K',
}

/** Canonical Chinese tier label for a Bilibili quality id (fallback Q<id>). */
export function biliQualityTierLabel(qn: number): string { return TIER_LABELS[qn] ?? `Q${qn}` }

/** Prefer the server's description at the same index as the advertised qn, else the canonical label. */
export function advertisedTierLabel(qn: number, advertised: number[], acceptDesc: string[]): string {
  const list = Array.isArray(advertised) ? advertised : []
  const desc = Array.isArray(acceptDesc) ? acceptDesc : []
  const i = list.indexOf(qn)
  const d = i >= 0 && typeof desc[i] === 'string' ? desc[i].trim() : ''
  return d || biliQualityTierLabel(qn)
}

export function formatBiliResolution(width: number, height: number): string {
  const w = Number(width), h = Number(height)
  return Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0 ? `${Math.round(w)}×${Math.round(h)}` : ''
}

export function formatBiliFrameRate(frameRate: string | number | undefined | null): string {
  // Accept rational strings such as "30000/1001" as delivered by some DASH responses; parseFloat would truncate them to the numerator.
  let n = 0
  if (typeof frameRate === 'number') n = frameRate
  else {
    const text = String(frameRate ?? '').trim()
    const ratio = text.match(/^(\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)$/)
    if (ratio) { const a = Number(ratio[1]), b = Number(ratio[2]); n = b > 0 ? a / b : 0 } else n = parseFloat(text)
  }
  if (!Number.isFinite(n) || n <= 0) return ''
  return `${Math.round(n * 100) / 100} FPS`
}

/** Build the diagnostic snapshot from one playurl response plus the stream actually handed to the player. */
function numericFrameRate(raw: string | number | undefined | null): number {
  const formatted = formatBiliFrameRate(raw)
  return formatted ? parseFloat(formatted) : 0
}

/** Pick the served-tier representative by the same priority playback uses: frame rate, then area, then bitrate. */
export function isBetterRepresentative(a: BiliServedTier, b: BiliServedTier): boolean {
  const fa = numericFrameRate(a.frameRate), fb = numericFrameRate(b.frameRate)
  if (fa !== fb) return fa > fb
  const aa = a.width * a.height, ab = b.width * b.height
  if (aa !== ab) return aa > ab
  return a.bandwidth > b.bandwidth
}

export function buildBiliStreamDiag(input: BiliStreamDiagInput): BiliStreamDiag {
  // Pair each raw advertised qn with its description at the same index BEFORE de-duplicating:
  // deduplicating first shifts every later index and makes labels point at the wrong description.
  const rawAdvertised = Array.isArray(input.advertised) ? input.advertised : []
  const rawDesc = Array.isArray(input.acceptDesc) ? input.acceptDesc : []
  const labelByQn = new Map<number, string>()
  const advertised: number[] = []
  for (let i = 0; i < rawAdvertised.length; i++) {
    const q = Number(rawAdvertised[i])
    if (!Number.isFinite(q) || q <= 0) continue
    const id = Math.trunc(q)
    if (!labelByQn.has(id)) {
      advertised.push(id)
      labelByQn.set(id, typeof rawDesc[i] === 'string' ? rawDesc[i].trim() : '')
    }
  }
  const labelFor = (qn: number): string => labelByQn.get(qn)?.trim() || advertisedTierLabel(qn, advertised, rawDesc)
  const raw = input.servedTiers ?? []
  const byQn = new Map<number, BiliServedTier>()
  for (const v of raw) {
    const qn = v.qn ?? v.id ?? 0
    if (!(qn > 0)) continue
    const prev = byQn.get(qn)
    const next: BiliServedTier = { qn, label: labelFor(qn), width: v.width, height: v.height, bandwidth: v.bandwidth, frameRate: formatBiliFrameRate(v.frameRate) }
    // Same tier is usually offered in several codecs; report the highest-bitrate variant's geometry.
    // Mirror playback: within one tier higher frame rate wins, then geometry, then bitrate.
    if (!prev || isBetterRepresentative(next, prev)) byQn.set(qn, next)
  }
  const served = [...byQn.values()].sort((a, b) => b.qn - a.qn)
  const progressiveOnly = raw.length === 0 && !!input.hasProgressive
  const servedMaxQn = served.length ? served[0].qn : 0
  const higherAdvertised = advertised.filter((q) => q > servedMaxQn).sort((a, b) => b - a)
  const played = input.played
  const playedId = played ? (played.qn ?? played.id ?? 0) : 0
  const playedQn = input.playedQn ?? (playedId > 0 ? playedId : 0)
  const playedCodecs = played?.codecs ?? ''
  const playedLabel = progressiveOnly || (!served.length && playedCodecs.includes('progressive')) ? '渐进式 MP4' : (playedQn > 0 ? labelFor(playedQn) : '未知档位')
  const servedComplete = raw.length > 0 && raw.some((v) => (v.qn ?? v.id ?? 0) > 0)
  // When only the played tier id is known, describe it from the delivered tier table instead of leaving geometry blank.
  const playedTier = !played || !(played.width > 0) ? byQn.get(playedQn) : undefined
  const playedWidth = played && played.width > 0 ? played.width : (playedTier?.width ?? 0)
  const playedHeight = played && played.height > 0 ? played.height : (playedTier?.height ?? 0)
  const playedFrameRate = played && formatBiliFrameRate(played.frameRate) ? formatBiliFrameRate(played.frameRate) : (playedTier?.frameRate ?? '')
  return {
    requestedQn: input.requestedQn, capQn: input.capQn, advertised, advertisedLabels: advertised.map((q) => labelFor(q)),
    served, servedMaxQn, higherAdvertised, servedComplete, playedQn, playedLabel,
    playedWidth, playedHeight, playedFrameRate, playedCodecs,
    progressiveOnly, loggedIn: input.loggedIn ?? null,
  }
}

/** Short one-line summary used as the headline in the player/settings diagnostics. */
export function biliClarityHeadline(d: BiliStreamDiag): string {
  let servedText: string
  if (d.progressiveOnly) servedText = '渐进式 MP4（未返回 DASH 档位表）'
  else if (d.served.length) {
    const top = d.served[0]
    const res = formatBiliResolution(top.width, top.height) || '分辨率未知'
    const fps = formatBiliFrameRate(top.frameRate)
    servedText = `${biliQualityTierLabel(d.servedMaxQn)}（${res}${fps ? ` @ ${fps}` : ''}）`
  } else servedText = '未收到 DASH 流清单'
  const playedRes = formatBiliResolution(d.playedWidth, d.playedHeight)
  const playedFps = formatBiliFrameRate(d.playedFrameRate)
  const playedFmt = d.playedWidth > 0 && d.playedHeight > 0
    ? `${d.playedLabel}（${playedRes}${playedFps ? ` @ ${playedFps}` : ''}）`
    : `${d.playedLabel}${playedFps ? `（${playedFps}）` : ''}`
  return `本次送达最高：${servedText} · 正在播放：${playedFmt}`
}

/** Human tier label with id for diagnostic copy, e.g. “超清 4K（120）”. */
export function biliTierWithId(qn: number): string { return `${biliQualityTierLabel(qn)}（${qn}）` }

/**
 * Full multi-line explanation of advertised vs delivered tiers and why this playback may not use the highest one.
 * The input may be either a catalog-wide response snapshot (`servedTiers` from the raw playurl) or the already
 * cap-filtered playlist (when `servedTiers` is absent). It never claims a paid wall was bypassed.
 */
export function biliClarityReportLines(d: BiliStreamDiag): string[] {
  const lines: string[] = []
  if (d.progressiveOnly) {
    lines.push('本次接口只返回渐进式 MP4，没有返回 DASH 档位清单，因此无法据此判断是否送达更高档位；实际分辨率请看播放器状态栏。')
    return lines
  }
  if (!d.served.length) {
    lines.push('本次响应没有包含可识别的 DASH 视频流档位。')
    return lines
  }
  const plainTiers = (ids: number[]) => ids.map((q) => biliQualityPlain(q)).join(' / ')
  lines.push(`接口标称：${d.advertised.length ? plainTiers(d.advertised) : '未返回'}。本次实际送达 ${d.served.length} 个 DASH 档位：${plainTiers(d.served.map((s) => s.qn))}；最高 ${d.served[0].label}${formatBiliResolution(d.served[0].width, d.served[0].height) ? '（' + formatBiliResolution(d.served[0].width, d.served[0].height) + (formatBiliFrameRate(d.served[0].frameRate) ? ' @ ' + formatBiliFrameRate(d.served[0].frameRate) : '') + '）' : ''}。accept_quality 只是稿件标称表，不代表当前会话都能取到。`)
  // A ceiling only blocks when a delivered tier would exceed it. When the delivered max already sits at
  // or below the ceiling, the cap is incidental (or at worst prevents asking above it); never blame it
  // for the absence of tiers the server did not deliver.
  // A cap is actively skipping delivered tiers whenever the response contains tiers above it.
  const capBlocked = d.capQn > 0 && d.servedMaxQn > d.capQn
  const capCoversMax = d.capQn > 0 && d.servedMaxQn > 0 && d.servedMaxQn <= d.capQn && d.advertised.some((q) => q > d.capQn)
  if (capBlocked) {
    const skipped = d.served.filter((s) => s.qn > d.capQn).map((s) => s.label).join('、')
    lines.push(`WPlayer 当前的清晰度上限是「${biliCapLabel(d.capQn)}」，因此本次送达的更高档位（${skipped}）被按设置跳过，正在播放 ${d.playedLabel}。需要更高清晰度时，请把上限改为“不限制（自动最高）”。`) }
  if (capCoversMax) {
    const beyond = d.advertised.filter((q) => q > d.capQn).sort((a, b) => b - a).slice(0, 3).map((q) => biliQualityTierLabel(q)).join('、')
    lines.push(`WPlayer 当前设有清晰度上限「${biliCapLabel(d.capQn)}」，所以本次请求不会超过它；本次实际送达最高为 ${d.served[0].label}。若账号本可取得更高档位（该稿件标称含 ${beyond} 等），需把上限改为“不限制（自动最高）”后再确认。`) }
  if (d.servedMaxQn >= 120) {
    lines.push(`本次已实际取到 ${d.served[0].label} 档位的流（${formatBiliResolution(d.served[0].width, d.served[0].height) || '分辨率未知'}${formatBiliFrameRate(d.served[0].frameRate) ? ' @ ' + formatBiliFrameRate(d.served[0].frameRate) : ''}），WPlayer 会直接请求最高档并交给本机解码器播放。若画面观感仍不够清晰，请到下方“视频播放诊断”核对实际输出分辨率、硬解后端与显示丢帧。`) }
  else if (d.higherAdvertised.length) {
    const wants = d.higherAdvertised.slice(0, 4).map((q) => biliQualityTierLabel(q)).join('、')
    let who = 'WPlayer 尚未确认当前 B 站登录状态。'
    if (d.loggedIn === false) who = 'WPlayer 当前未登录 B 站。'
    else if (d.loggedIn === true) who = 'WPlayer 当前已登录 B 站，但本次响应仍未包含这些档位。'
    lines.push(`标称还有 ${wants}，但本次最高只送达 ${d.served[0].label}。按 B 站清晰度规则，4K/HDR/8K、高码率和高帧率档位需相应会员权益，且片源本身要提供这些档位；${who}最终以账号权益和接口实际返回为准，WPlayer 不会绕过付费或会员限制。`) }
  if (d.playedQn > 0 && d.playedQn < d.servedMaxQn && !capBlocked) {
    lines.push(`当前正在播放的是较低档位「${d.playedLabel}」，而本次响应还包含更高的「${d.served[0].label}」；可在清晰度列表中手动切换到更高档位。`) }
  return lines
}

function biliQualityPlain(qn: number): string { return biliQualityTierLabel(qn).replace(/^(极速|流畅|清晰|高清|超清|超高清) /, '') }

function biliCapLabel(cap: number): string {
  const names: Record<number, string> = { 127: '8K', 126: '杜比视界', 125: 'HDR', 120: '4K', 116: '1080P 60帧', 112: '1080P 高码率', 80: '1080P', 64: '720P', 32: '480P', 16: '360P' }
  return names[cap] ? `${names[cap]}（${cap}）` : String(cap)
}
