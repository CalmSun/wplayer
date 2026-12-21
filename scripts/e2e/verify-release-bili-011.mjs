import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const vid = () => page.evaluate(() => { const v = document.querySelector('.vs-video'); return v ? { paused: v.paused, t: +v.currentTime.toFixed(1), w: v.videoWidth, h: v.videoHeight } : null })
try {
  await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click()
  await page.waitForTimeout(3500)
  const input = page.locator('.bili-view .search-input input')
  await input.fill('Never Gonna Give You Up 官方 MV')
  await input.press('Enter')
  await page.waitForTimeout(3500)
  await page.locator('.bili-view .card .art').first().click()
  for (let i = 0; i < 14; i++) { await page.waitForTimeout(800); const ok = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v && v.currentTime > 1.2 && !v.paused }); if (ok) break }
  await page.waitForTimeout(5000)
  await page.mouse.move(700, 450); await page.mouse.move(720, 460); await page.waitForTimeout(500)
  log('release bili playing:', JSON.stringify(await vid()), '|', (await page.locator('.vs-statline').innerText()).replace(/\n+/g, ' '))
  log('quality chip:', await page.locator('.vs-ctl-chip').first().innerText())
  await shot('v011-05-bili-playing-release')
  // open quality menu
  const qBtn = page.locator('.vs-ctl-chip').filter({ hasText: /P|流畅|高清|自动|原画/ }).first()
  await qBtn.click({ timeout: 8000 }); await page.waitForTimeout(700)
  await shot('v011-06-bili-quality-release')
  const items = page.locator('.pop-panel .pop-item')
  log('quality items:', (await items.allInnerTexts()).map(s => s.replace(/\n+/g, ' ')).join(' | '))
  await items.last().click(); await page.waitForTimeout(5000)
  log('after switch:', JSON.stringify(await vid()), 'chip:', await page.locator('.vs-ctl-chip').first().innerText())
  // open danmaku settings and adjust
  await page.mouse.move(700, 450); await page.mouse.move(710, 455); await page.waitForTimeout(300)
  await page.locator('.vs-ctl-chip').filter({ hasText: '弹幕设置' }).click({ timeout: 8000 }); await page.waitForTimeout(700)
  await shot('v011-08-bili-dm-settings-release')
  await page.locator('.dm-panel input[type=range]').nth(3).fill('1.4')
  await page.waitForTimeout(800)
  log('speed label after change:', (await page.locator('.dm-panel .dm-slider').nth(3).innerText()).replace(/\n+/g, ' '))
  await page.locator('.vs-ctl-chip').filter({ hasText: '弹幕设置' }).click({ timeout: 8000 })
  await page.waitForTimeout(500)
  await page.mouse.move(700, 450); await page.mouse.move(710, 455); await page.waitForTimeout(500)
  await shot('v011-07-bili-after-switch-release')
  // leave to pages and return
  await page.locator('.sidebar .nav-item').filter({ hasText: '我的歌单' }).click(); await page.waitForTimeout(1600)
  log('left: h1=', await page.locator('.pages-layer h1').first().innerText(), 'video:', JSON.stringify(await vid()))
  await page.locator('.playerbar .cover').click(); await page.waitForTimeout(1500)
  log('returned: video:', JSON.stringify(await vid()), 'stage visible:', await page.locator('.video-stage').isVisible())
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
log('errors:', JSON.stringify(errors.slice(0, 6)))
await browser.close()
