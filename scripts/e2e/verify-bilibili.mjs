import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
await page.keyboard.press('Escape')
await page.waitForTimeout(700)
await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click()
await page.waitForTimeout(3500)
log('BILI h1:', await page.locator('h1').first().innerText())
log('BILI cards:', await page.locator('.bili-view .card').count())
await shot('real-12-bilibili-popular')
// search
const input = page.locator('.bili-view .search-input input')
await input.fill('周杰伦 晴天 MV')
await input.press('Enter')
await page.waitForTimeout(3500)
log('search cards:', await page.locator('.bili-view .card').count())
await shot('real-13-bilibili-search')
// play first video
const firstCard = page.locator('.bili-view .card').first()
log('first card:', (await firstCard.innerText()).replace(/\n+/g, ' | ').slice(0, 100))
await firstCard.locator('.art').click()
for (let i = 0; i < 8; i++) {
  await page.waitForTimeout(1500)
  const vs = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { src: (v.currentSrc || v.src || '').slice(0, 60), paused: v.paused, t: v.currentTime, d: v.duration, rs: v.readyState, err: v.error && v.error.code } : null })
  log('video', i, JSON.stringify(vs))
  if (vs && vs.t > 1) break
}
await page.waitForTimeout(2500)
await shot('real-14-bilibili-video')
log('danmaku layer items:', await page.locator('.dm-item').count())
log('status:', JSON.stringify(await inv('audio_status')))
log('errors:', JSON.stringify(errors.slice(0, 10), null, 2))
await browser.close()
