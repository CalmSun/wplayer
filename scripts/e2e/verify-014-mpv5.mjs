import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv8.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  const clicked = await page.evaluate(() => { const cards = Array.from(document.querySelectorAll('.video-card')); const c = cards.find(e => e.textContent.includes('极光演示片段')); if (!c) return 'not found'; const btn = c.querySelector('.vc-play') || c; btn.click(); return 'clicked ' + btn.className })
  log('click:', clicked)
  await wait(6000)
  let st = await inv('mpv_state'); log('mpv state:', JSON.stringify(st))
  const dom = await page.evaluate(() => ({ stage: !!document.querySelector('.video-stage'), surface: (() => { const e = document.querySelector('.mpv-surface'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), dpr: devicePixelRatio, disp: getComputedStyle(e).display } })(), text: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '), title: (document.querySelector('.vs-name')?.textContent || '') }))
  log('dom:', JSON.stringify(dom))
  const samples = []
  for (let i = 0; i < 8; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(1)); await wait(500) }
  log('samples:', samples.join(' '))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
  // also test pause/resume/seek via API
  await inv('mpv_set_pause', { paused: true }); await wait(600); const p1 = await inv('mpv_state'); log('after pause pos:', p1.positionMs, 'paused:', p1.paused)
  await inv('mpv_set_pause', { paused: false }); await wait(900); const p2 = await inv('mpv_state'); log('after resume pos:', p2.positionMs, 'paused:', p2.paused)
  await inv('mpv_seek', { ms: 5000 }); await wait(900); const p3 = await inv('mpv_state'); log('after seek pos:', p3.positionMs)
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-mpv-demo.png' }).catch((e) => log('shot err', e.message.slice(0, 60)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
