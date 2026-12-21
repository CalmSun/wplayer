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
await page.waitForTimeout(1500)
// go to local
await page.locator('.sidebar .nav-item').filter({ hasText: '本地曲库' }).click()
await page.waitForTimeout(1500)
// click 视频 tab
await page.locator('.toolbar .tab').filter({ hasText: '视频' }).click()
await page.waitForTimeout(1000)
log('video cards:', await page.locator('.video-card').count())
await page.locator('.vc-thumb').first().click()
await page.waitForTimeout(4500)
log('video stage visible:', await page.locator('.video-stage').count())
let vs = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { src: v.currentSrc.slice(0, 70), paused: v.paused, t: v.currentTime, d: v.duration, rs: v.readyState, w: v.videoWidth, h: v.videoHeight, err: v.error && v.error.code } : null })
log('local video state:', JSON.stringify(vs))
const st = await inv('audio_status'); log('audio status during video:', JSON.stringify(st))
await shot('v011-03-local-video')
// now navigate away via sidebar while video plays
await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click()
await page.waitForTimeout(2000)
log('after sidebar click from video: pages h1=', await page.locator('.pages-layer h1').first().innerText(), 'video-stage count:', await page.locator('.video-stage').count())
vs = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: v.currentTime } : null })
log('video element after leaving stage:', JSON.stringify(vs))
log('playerbar title:', await page.locator('.playerbar .title').innerText())
// click cover to bring video stage back
await page.locator('.playerbar .cover').click()
await page.waitForTimeout(2500)
log('video stage back:', await page.locator('.video-stage').count())
vs = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: v.currentTime, src: v.currentSrc.slice(0, 70) } : null })
log('video state after return:', JSON.stringify(vs))
await shot('v011-04-video-returned')
log('errors:', JSON.stringify(errors.slice(0, 10), null, 2))
await browser.close()
