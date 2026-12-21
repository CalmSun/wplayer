import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14bili.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await inv('mpv_stop').catch(() => {})
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('哔哩哔哩')); if (el) el.click() })
  await wait(5000)
  log('hash:', await page.evaluate(() => location.hash))
  const cards = await page.evaluate(() => Array.from(document.querySelectorAll('.media-card')).map(e => e.textContent.replace(/\s+/g, ' ').slice(0, 30)))
  log('cards:', cards.length, cards.slice(0, 3).join(' || '))
  const clicked = await page.evaluate(() => { const c = document.querySelector('.media-card'); if (!c) return 'no card'; c.click(); return 'clicked' })
  log('click:', clicked)
  await wait(12000)
  let st = await inv('mpv_state'); log('bili mpv:', JSON.stringify({ active: st.active, pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps, paused: st.paused, tracks: st.tracks?.map(t => t.kind + ':' + (t.codec || t.title)) }))
  const samples = []
  for (let i = 0; i < 6; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames + ':' + s.videoW + 'x' + s.videoH); await wait(700) }
  log('samples pos:dropped:res:', samples.join(' '))
  const dom = await page.evaluate(() => ({ stat: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '), title: document.querySelector('.vs-name')?.textContent, dm: (document.querySelector('.glass-chip[title*="弹幕"]')?.textContent || '').replace(/\s+/g, ' ').trim() }))
  log('dom:', JSON.stringify(dom))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-release-bili-mpv.png' }).catch((e) => log('shot err', e.message.slice(0, 60)))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
