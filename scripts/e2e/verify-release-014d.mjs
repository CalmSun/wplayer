import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14bili3.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  // click the 热门 subtab
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.subtab')).find(e => e.textContent.trim() === '热门'); if (el) el.click() })
  await wait(6000)
  const cards = await page.evaluate(() => Array.from(document.querySelectorAll('.bili-card, .video-card, .media-card, .bcard, .b-card')).length)
  const cls = await page.evaluate(() => { const el = document.querySelector('.view'); return Array.from(el.querySelectorAll('[class*="card"]')).slice(0, 6).map(e => e.className) })
  log('cards:', cards, 'card classes:', cls.join(' || '))
  const clicked = await page.evaluate(() => { const el = document.querySelector('[class*="card"]'); if (!el) return 'none'; el.click(); return 'clicked ' + el.className })
  log('click:', clicked)
  await wait(16000)
  let st = await inv('mpv_state'); log('bili mpv:', JSON.stringify({ active: st.active, pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps, paused: st.paused, sub: st.subtitle }))
  const samples = []
  for (let i = 0; i < 5; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames + ':' + s.videoW + 'x' + s.videoH); await wait(700) }
  log('samples:', samples.join(' '))
  const dom = await page.evaluate(() => ({ stat: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '), title: document.querySelector('.vs-name')?.textContent, dm: (document.querySelector('.glass-chip[title*="弹幕"]')?.textContent || '').replace(/\s+/g, ' ').trim() }))
  log('dom:', JSON.stringify(dom))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-release-bili-mpv.png' }).catch((e) => log('shot err', e.message.slice(0, 60)))
  log('errors:', JSON.stringify(errors.slice(0, 6)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 300)) }
await browser.close().catch(() => {})
process.exit(0)
