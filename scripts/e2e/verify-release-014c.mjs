import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14bili2.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  log('hash:', await page.evaluate(() => location.hash))
  const info = await page.evaluate(() => ({ viewCls: document.querySelector('.view')?.className, cards: Array.from(document.querySelectorAll('.b-card, .bili-card, .video-card, .media-card, .card')).length, body: (document.querySelector('.view')?.innerText || '').replace(/\s+/g, ' ').slice(0, 400) }))
  log('info:', JSON.stringify(info))
  // click first card-like item
  const clicked = await page.evaluate(() => { const el = document.querySelector('.b-card, .bili-card, .video-card, .media-card'); if (!el) return 'none'; el.click(); return 'clicked ' + el.className })
  log('click:', clicked)
  await wait(14000)
  let st = await inv('mpv_state'); log('bili mpv:', JSON.stringify({ active: st.active, pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps, paused: st.paused }))
  const samples = []
  for (let i = 0; i < 5; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames + ':' + s.videoW + 'x' + s.videoH); await wait(700) }
  log('samples:', samples.join(' '))
  log('errors:', JSON.stringify(errors.slice(0, 6)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 300)) }
await browser.close().catch(() => {})
process.exit(0)
