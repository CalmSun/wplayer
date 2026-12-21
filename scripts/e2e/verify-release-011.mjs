import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
try {
  await page.waitForTimeout(3000)
  log('release url:', page.url(), 'title:', await page.title())
  log('app_info version:', (await inv('app_info')).version)
  // 1) music now-playing -> navigate away
  await page.evaluate(() => { location.hash = '#/local' })
  await page.waitForTimeout(1800)
  await page.locator('.trow').filter({ hasText: '极光序曲' }).first().dblclick()
  await page.waitForTimeout(3500)
  await page.locator('.playerbar .cover').click()
  await page.waitForTimeout(2200)
  log('now stage visible:', await page.locator('.now-playing').isVisible(), 'title:', await page.locator('.track-title').innerText())
  await shot('v011-01-nowplaying-release')
  await page.locator('.sidebar .nav-item').filter({ hasText: '我的歌单' }).click()
  await page.waitForTimeout(1500)
  log('after nav: pages h1=', await page.locator('.pages-layer h1').first().innerText(), 'now stage visible:', await page.locator('.now-playing').isVisible().catch(() => false), 'audio:', (await inv('audio_status')).state)
  // 2) local video
  await page.locator('.sidebar .nav-item').filter({ hasText: '本地曲库' }).click()
  await page.waitForTimeout(1200)
  await page.locator('.toolbar .tab').filter({ hasText: '视频' }).click()
  await page.waitForTimeout(800)
  const cards = await page.locator('.video-card').count()
  log('local video cards:', cards)
  await page.locator('.video-card').filter({ hasText: '极光演示片段' }).locator('.vc-thumb').click().catch(async () => { await page.locator('.vc-thumb').last().click() })
  await page.waitForTimeout(4500)
  const lv = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: +v.currentTime.toFixed(1), w: v.videoWidth, h: v.videoHeight, src: v.currentSrc.slice(0, 60) } : null })
  log('local video:', JSON.stringify(lv))
  await page.waitForTimeout(1500)
  log('stat:', (await page.locator('.vs-statline').innerText()).replace(/\n+/g, ' '))
  await shot('v011-03-local-video-release')
  // navigate away during local video
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click()
  await page.waitForTimeout(1800)
  log('after nav during video: h1=', await page.locator('.pages-layer h1').first().innerText(), 'video:', JSON.stringify(await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: +v.currentTime.toFixed(1) } : null })))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
log('errors:', JSON.stringify(errors.slice(0, 8), null, 2))
await browser.close()
