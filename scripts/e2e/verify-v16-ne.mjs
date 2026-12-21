import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v16debug.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await page.reload({ waitUntil: 'domcontentloaded' }).catch(() => {})
  await wait(5500)
  const overlay = await page.evaluate(() => { const o = document.querySelector('vite-error-overlay'); return o && o.shadowRoot ? o.shadowRoot.textContent.slice(0, 120) : '' })
  log('overlay:', overlay)
  log('version:', (await inv('app_info')).version)
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('网易云音乐')); if (el) el.click() })
  await wait(4500)
  log('ne tabs:', (await page.locator('.ne-view .subtab').allInnerTexts()).map(t => t.trim()).join(' | '))
  await page.locator('.ne-view .subtab', { hasText: '我的音乐' }).click()
  await wait(6500)
  log('my music: liked rows=', await page.locator('.ne-view .trow').count(), 'liked header=', await page.locator('.ne-view h2', { hasText: '我喜欢的音乐' }).count())
  const cards = page.locator('.ne-view .card-grid .media-card, .ne-view .card-grid .card')
  log('my playlist cards:', await cards.count())
  if (await cards.count()) { await cards.first().click({ force: true }); await wait(5000) }
  log('playlist view tracks:', await page.locator('.ne-view .trow').count(), 'heart btn:', await page.locator('.ne-view button', { hasText: '心动模式' }).count())
  const heartBtn = page.locator('.ne-view button', { hasText: '心动模式' }).first()
  if (await heartBtn.count()) { await heartBtn.click({ force: true }); await wait(8000) }
  const toasts1 = await page.locator('.toast, .toasts > div').allInnerTexts().catch(() => [])
  log('toasts after heart:', toasts1.map(t => t.trim()).join(' || ').slice(0, 300))
  let st = null; try { st = await inv('audio_status') } catch (e) { st = String(e) }
  log('audio_status:', JSON.stringify(st).slice(0, 260))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-heartbeat.png' }).catch(() => {})
  await page.locator('.ne-view .subtab', { hasText: '音乐云盘' }).click()
  await wait(9000)
  log('cloud view: section=', await page.locator('.ne-view h2', { hasText: '音乐云盘' }).count(), 'rows=', await page.locator('.ne-view .trow').count(), 'head=', (await page.locator('.ne-view .section-head .muted').allInnerTexts()).join(',').slice(0, 80))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-cloud-drive.png' }).catch(() => {})
  log('errors:', JSON.stringify(errors.slice(0, 10)))
} catch (e) { log('TEST ERROR:', String(e.message).slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
