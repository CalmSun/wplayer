import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420') && !p.url().includes('lyrics=1'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
try {
  await page.waitForTimeout(2500)
  // play netease song
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await page.waitForTimeout(3500)
  await page.locator('.subtab').filter({ hasText: '官方榜单' }).click(); await page.waitForTimeout(1000)
  await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await page.waitForTimeout(4000)
  await page.locator('.ne-view .list-card .trow').nth(1).dblclick(); await page.waitForTimeout(5000)
  log('audio:', JSON.stringify(await inv('audio_status')))
  await page.locator('.playerbar .cover').click(); await page.waitForTimeout(4000)
  log('now stage visible:', await page.locator('.now-playing').isVisible(), 'active lyric:', await page.locator('.lyric-line.active').innerText().catch(() => '(none)'))
  log('ticker:', await page.locator('.lyric-ticker').innerText().catch(() => '(none)'))
  await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click()
  await page.waitForTimeout(3500)
  log('lyrics_window_state:', await inv('lyrics_window_state'))
  const pages = ctx.pages()
  log('pages:', pages.map(p => p.url()))
  const lyr = pages.find(p => p.url().includes('lyrics=1'))
  if (lyr) {
    log('lyrics body:', (await lyr.locator('body').innerText()).replace(/\n+/g, ' | ').slice(0, 200))
    await lyr.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v012-07-desktop-lyrics.png' }).catch(e => log('lyr shot err', e.message.slice(0, 100)))
  }
  await shot('v012-06-nowplaying-desktoplyrics')
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
log('errors:', JSON.stringify(errors.slice(0, 6)))
await browser.close()
process.exit(0)
