import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2500)
  log('version:', (await inv('app_info')).version)
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(3000)
  await page.locator('.subtab').filter({ hasText: '官方榜单' }).click(); await wait(1000)
  await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await wait(4000)
  await page.locator('.ne-view .list-card .trow').nth(1).dblclick(); await wait(5000)
  log('audio:', JSON.stringify(await inv('audio_status')))
  await page.locator('.playerbar .cover').click(); await wait(3500)
  log('now stage:', await page.locator('.now-playing').isVisible(), 'active:', await page.locator('.lyric-line.active').innerText().catch(() => '(none)'))
  await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(4000)
  log('lyrics window state:', await inv('lyrics_window_state'))
  const pages = ctx.pages()
  log('pages:', pages.map(p => p.url()))
  const lyr = pages.find(p => p.url().includes('lyrics=1'))
  if (lyr) { log('lyrics body:', (await lyr.locator('body').innerText()).replace(/\n+/g, ' | ').slice(0, 180)); await lyr.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v012-07-desktop-lyrics.png' }).catch(e => log('lyr shot err', e.message.slice(0, 100))) }
  await shot('v012-06-nowplaying-desktoplyrics-release')
  log('errors:', JSON.stringify(errors.slice(0, 6)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
process.exit(0)
