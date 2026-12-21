import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14bili4.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await inv('mpv_stop').catch(() => {})
  const popular = await inv('bili_popular', { limit: 4 })
  log('popular count:', popular.length, 'first:', popular[0]?.title?.slice(0, 30), popular[0]?.nativeId)
  const bvid = popular[0].nativeId
  const view = await inv('bili_view', { bvid })
  const cid = view.item.cid
  log('cid:', cid, 'aid:', view.aid)
  const info = await inv('bili_playurl', { bvid, cid, qn: 80, progressive: false })
  log('playinfo quality:', info.quality, 'videos:', info.videos.length, 'audios:', info.audios.length, 'progressive:', info.progressive.length)
  const vids = [...info.videos].sort((a, b) => b.bandwidth - a.bandwidth)
  const best = vids.find(v => v.id === info.quality) || vids[0]
  const aud = [...info.audios].sort((a, b) => b.bandwidth - a.bandwidth)[0]
  log('best video:', best?.id, best?.codecs, best?.width + 'x' + best?.height, 'audio:', aud?.id, aud?.codecs)
  const vurl = await inv('proxy_url', { url: best.url, referer: 'https://www.bilibili.com/' })
  const aurl = await inv('proxy_url', { url: aud.url, referer: 'https://www.bilibili.com/' })
  let st = await inv('mpv_open', { url: vurl, startMs: 0, paused: false, audioOnly: false, title: popular[0].title })
  if (aurl) await inv('mpv_audio_add', { url: aurl })
  await wait(9000)
  st = await inv('mpv_state'); log('bili mpv:', JSON.stringify({ active: st.active, pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps, paused: st.paused }))
  const samples = []
  for (let i = 0; i < 6; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames); await wait(700) }
  log('samples:', samples.join(' '))
  await inv('mpv_stop')
} catch (e) { log('ERR ' + e.message.slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
