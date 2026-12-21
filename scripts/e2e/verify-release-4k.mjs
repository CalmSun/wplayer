import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
page.on('crash', () => console.log('PAGE CRASHED'))
const log = (...a) => console.log(...a)
const vid = () => page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: +v.currentTime.toFixed(1), w: v.videoWidth, h: v.videoHeight, rs: v.readyState } : null })
try {
  log('before leaving: ', JSON.stringify(await vid()))
  await page.locator('.sidebar .nav-item').filter({ hasText: '我的歌单' }).click()
  await page.waitForTimeout(2500)
  log('pages h1:', await page.locator('.pages-layer h1').first().innerText(), 'video while browsing:', JSON.stringify(await vid()))
  await page.locator('.playerbar .cover').click()
  await page.waitForTimeout(2000)
  log('back to stage:', JSON.stringify(await vid()))
  // now play a big 4K user video (the middle one) to see performance and stability
  await page.locator('.sidebar .nav-item').filter({ hasText: '本地曲库' }).click()
  await page.waitForTimeout(1500)
  const card = page.locator('.video-card').filter({ hasText: '第7期中' }).first()
  await card.locator('.vc-thumb').click()
  for (let i = 0; i < 8; i++) {
    await page.waitForTimeout(1500)
    const st = await vid().catch(e => 'EVAL ERR ' + e.message.slice(0, 100))
    const stat = await page.locator('.vs-statline').innerText().then(t => t.replace(/\n+/g, ' ')).catch(() => '')
    log('4K t+' + ((i + 1) * 1.5).toFixed(1) + 's', JSON.stringify(st), stat)
    if (typeof st === 'string') break
  }
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v011-04-local-4k-release.png' })
} catch (e) { log('TEST ERROR:', e.message.slice(0, 300)) }
log('errors:', JSON.stringify(errors.slice(0, 6)))
await browser.close()
