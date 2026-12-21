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
// The netease view is open on playlist. Click play on second track "伞" (may be VIP). We'll try first 4 tracks until one plays.
const rows = page.locator('.list-card .trow')
const n = Math.min(await rows.count(), 6)
for (let i = 0; i < n; i++) {
  const title = (await rows.nth(i).locator('.ttitle').innerText()).replace(/\n+/g, ' ').trim()
  await rows.nth(i).dblclick()
  await page.waitForTimeout(4500)
  const st = await inv('audio_status')
  log('try', i, title, '->', JSON.stringify(st))
  if (st.state === 'playing' || st.state === 'loading') break
}
await page.waitForTimeout(3000)
log('final status:', JSON.stringify(await inv('audio_status')))
log('playerbar:', (await page.locator('.playerbar .title').innerText()), '/', (await page.locator('.playerbar .sub').innerText()).replace(/\n+/g, ' '))
const sp = await inv('audio_spectrum'); log('spectrumMax', Math.max(...sp).toFixed(3))
await shot('real-10-netease-playing')
await page.locator('.playerbar .cover').click()
await page.waitForTimeout(3500)
log('nowplaying title:', await page.locator('.track-title').innerText())
log('lyrics total:', await page.locator('.lyric-line').count(), 'active:', await page.locator('.lyric-line.active').innerText().catch(() => '(none)'))
log('translation count:', await page.locator('.translation').count(), 'romanization count:', await page.locator('.romanization').count(), 'karaoke words:', await page.locator('.kw').count())
await shot('real-11-netease-nowplaying')
log('errors:', JSON.stringify(errors.slice(0, 10), null, 2))
await browser.close()
