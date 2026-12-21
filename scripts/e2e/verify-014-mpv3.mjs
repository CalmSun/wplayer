import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv4.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  // stop direct test playback, then navigate UI
  await inv('mpv_stop'); await wait(800)
  await page.locator('.sidebar .nav-item').filter({ hasText: '本地曲库' }).first().click({ timeout: 5000 })
  await wait(2500)
  log('hash:', await page.evaluate(() => location.hash))
  const bodyText = (await page.locator('body').innerText()).replace(/\s+/g, ' ')
  log('view head:', bodyText.slice(0, 300))
  const btns = await page.locator('button, .tab, .pill, .chip, .seg-btn').allInnerTexts().catch(() => [])
  log('buttons:', btns.slice(0, 45).map(t => t.trim().replace(/\s+/g, ' ').slice(0, 12)).join(' | '))
  const vt = page.locator('button, .tab, .pill, .chip, .seg-btn').filter({ hasText: /^视频/ }).first()
  if (await vt.count()) { await vt.click({ timeout: 4000 }).catch((e) => log('vt err', e.message.slice(0, 60))); await wait(1500) }
  log('after tab body:', (await page.locator('body').innerText()).replace(/\s+/g, ' ').slice(0, 500))
  const cardSel = '.media-card, .video-card, .vrow, .lib-card, .card'
  const cards = await page.locator(cardSel).allInnerTexts().catch(() => [])
  log('cards:', cards.length, cards.slice(0, 8).map(t => t.replace(/\s+/g, ' ').slice(0, 40)).join(' || '))
  const target = page.locator(cardSel).filter({ hasText: '极光演示片段' }).first()
  log('target count:', await target.count())
  if (await target.count()) { await target.click({ timeout: 4000 }).catch((e) => log('click card err', e.message.slice(0, 60))); await wait(7000) }
  let st = await inv('mpv_state'); log('mpv state:', JSON.stringify(st))
  const dom = await page.evaluate(() => ({ stage: !!document.querySelector('.video-stage'), surface: (() => { const e = document.querySelector('.mpv-surface'); if (!e) return null; const r = e.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), dpr: devicePixelRatio, disp: getComputedStyle(e).display } })(), text: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' ') }))
  log('dom:', JSON.stringify(dom))
  const samples = []
  for (let i = 0; i < 6; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(1)); await wait(500) }
  log('samples:', samples.join(' '))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
