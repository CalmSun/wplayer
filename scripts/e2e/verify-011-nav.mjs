import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
await page.waitForTimeout(2500)
await page.evaluate(() => { location.hash = '#/local' })
await page.waitForTimeout(2500)
log('h1:', await page.locator('h1').first().innerText())
// 1. Play a music track and open Now Playing, then navigate away to another page
await page.locator('.trow').filter({ hasText: '极光序曲' }).first().dblclick()
await page.waitForTimeout(3500)
log('after play: title=', await page.locator('.playerbar .title').innerText(), 'stage text nowplaying?', await page.locator('.now-playing').count())
// open now stage via playerbar cover click
await page.locator('.playerbar .cover').click()
await page.waitForTimeout(2000)
log('now-playing visible:', await page.locator('.now-playing').count(), 'title:', await page.locator('.track-title').innerText().catch(() => '(none)'))
await shot('v011-01-nowplaying')
// now click sidebar "哔哩哔哩" to navigate away
await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click()
await page.waitForTimeout(2500)
log('after sidebar click: h1=', await page.locator('.pages-layer h1').first().innerText(), 'now-playing count:', await page.locator('.now-playing').count())
log('audio still playing?', JSON.stringify(await inv('audio_status')))
await shot('v011-02-bilibili-page')
log('errors:', JSON.stringify(errors.slice(0, 8), null, 2))
await browser.close()
