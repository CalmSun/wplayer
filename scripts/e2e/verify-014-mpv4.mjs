import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv6.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('button, .tab, .pill, .chip, .seg-btn, [role=tab]')).find(e => /^视频/.test(e.textContent.trim())); if (el) el.click() })
  await wait(1800)
  const cards = await page.evaluate(() => Array.from(document.querySelectorAll('.media-card, .video-card, .vrow, .lib-card, .video-item, .card')).map(e => e.textContent.replace(/\s+/g, ' ').slice(0, 50)))
  log('cards:', cards.length, cards.slice(0, 10).join(' || '))
  // click the card whose text contains 极光演示片段
  const clicked = await page.evaluate(() => { const cards = Array.from(document.querySelectorAll('.media-card, .video-card, .vrow, .lib-card, .video-item, .card')); const c = cards.find(e => e.textContent.includes('极光演示片段')); if (!c) return 'not found'; c.click(); return 'clicked' })
  log('click:', clicked)
  await wait(8000)
  let st = await inv('mpv_state'); log('mpv state:', JSON.stringify(st))
  const dom = await page.evaluate(() => ({ stage: !!document.querySelector('.video-stage'), surface: (() => { const e = document.querySelector('.mpv-surface'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), dpr: devicePixelRatio, disp: getComputedStyle(e).display } })(), text: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '), title: (document.querySelector('.vs-name')?.textContent || '') }))
  log('dom:', JSON.stringify(dom))
  const samples = []
  for (let i = 0; i < 6; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(1)); await wait(500) }
  log('samples:', samples.join(' '))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
