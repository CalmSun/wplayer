import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const vid = () => page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: +v.currentTime.toFixed(1), w: v.videoWidth, h: v.videoHeight, src: (v.currentSrc || '').slice(-24) } : null })
// Quality panel is open from previous run; click the lower quality
const items = page.locator('.pop-panel .pop-item')
const n = await items.count()
log('quality items:', n, (await items.allInnerTexts()).map(s => s.replace(/\n+/g, ' ')).join(' | '))
if (n > 1) { await items.nth(n - 1).click(); await page.waitForTimeout(5500) }
log('after switch:', JSON.stringify(await vid()))
log('chip:', await page.locator('.vs-ctl-chip').first().innerText().catch(() => '(none)'))
log('statline:', (await page.locator('.vs-statline').innerText()).replace(/\n+/g, ' '))
await page.mouse.move(700, 450); await page.mouse.move(710, 455); await page.waitForTimeout(500)
await shot('v011-07-bili-after-switch')
// measure fps for 3 seconds from statline
for (let i = 0; i < 3; i++) { await page.waitForTimeout(1000); log('stat', (await page.locator('.vs-statline').innerText()).replace(/\n+/g, ' ')) }
// open danmaku settings
await page.locator('.vs-ctl-chip').filter({ hasText: '弹幕设置' }).click()
await page.waitForTimeout(700)
await shot('v011-08-bili-dm-settings')
log('dm panel text:', (await page.locator('.dm-panel').innerText()).replace(/\n+/g, ' | ').slice(0, 260))
log('errors:', JSON.stringify(errors.slice(0, 8), null, 2))
await browser.close()
