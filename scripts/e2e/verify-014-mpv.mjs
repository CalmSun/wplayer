import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2000)
  log('mpv available:', await inv('mpv_available'))
  log('mpv state initial:', JSON.stringify(await inv('mpv_state')))
  // go to local library
  if (await page.locator('.now-playing').count()) { await page.locator('.now-playing button').first().click().catch(() => {}); await wait(600) }
  await page.locator('.sidebar .nav-item').filter({ hasText: '本地曲库' }).click(); await wait(3000)
  log('hash:', await page.evaluate(() => location.hash))
  const texts = await page.locator('.page, main, .view').first().innerText().catch(() => '')
  log('view head:', texts.replace(/\s+/g, ' ').slice(0, 220))
  // find video tab
  const vt = page.locator('button, .tab, .pill, .chip').filter({ hasText: /视频/ }).first()
  log('video tab count:', await page.locator('button, .tab, .pill, .chip').filter({ hasText: /视频/ }).count())
  if (await vt.count()) { await vt.click(); await wait(1500) }
  const cards = await page.locator('.media-card, .vrow, .video-card, .lib-video').allInnerTexts().catch(() => [])
  log('cards:', cards.length, cards.slice(0, 6).map(t => t.replace(/\s+/g, ' ').slice(0, 40)).join(' || '))
  // find a card with 极光演示片段 or 4K
  const target = page.locator('.media-card, .vrow, .video-card').filter({ hasText: '极光演示片段' }).first()
  log('target count:', await target.count())
  if (await target.count()) { await target.click(); await wait(9000) }
  let st = await inv('mpv_state'); log('mpv state after play demo:', JSON.stringify(st))
  const dom = await page.evaluate(() => ({ stage: !!document.querySelector('.video-stage'), surface: (() => { const e = document.querySelector('.mpv-surface'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), dpr: devicePixelRatio } })(), text: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' ') }))
  log('dom:', JSON.stringify(dom))
  // sample positions
  const samples = []
  for (let i = 0; i < 6; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(1)); await wait(500) }
  log('samples:', samples.join(' '))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
