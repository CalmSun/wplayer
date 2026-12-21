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
await page.waitForTimeout(2000)
// rescan to refresh modified file
await inv('library_scan_configured')
await page.reload({ waitUntil: 'domcontentloaded' })
await page.waitForTimeout(3500)
await page.evaluate(() => { location.hash = '#/local' })
await page.waitForTimeout(1800)
const row = page.locator('.trow').filter({ hasText: '极光序曲' }).first()
await row.dblclick()
for (let i = 0; i < 4; i++) {
  await page.waitForTimeout(1300)
  const st = await inv('audio_status')
  const sp = await inv('audio_spectrum')
  log('t+' + ((i+1)*1.3).toFixed(1) + 's', JSON.stringify(st), 'spectrumMax', Math.max(...sp).toFixed(3))
}
await shot('real-05-local-playing')
await page.locator('.playerbar .cover').click()
await page.waitForTimeout(3200)
log('nowplaying title:', await page.locator('.track-title').innerText())
log('active lyric:', await page.locator('.lyric-line.active').innerText().catch(() => '(none)'))
log('lyrics total:', await page.locator('.lyric-line').count())
const st2 = await inv('audio_status'); log('status at capture', JSON.stringify(st2))
await shot('real-06-nowplaying')
log('errors:', JSON.stringify(errors.slice(0, 10), null, 2))
await browser.close()
