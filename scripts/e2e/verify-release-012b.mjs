import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
page.on('crash', () => console.log('PAGE CRASHED'))
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  // close comments drawer
  if (await page.locator('.cmb').count()) { await page.locator('.cmb .cmb-head .icon-btn').last().click(); await wait(600) }
  // EQ panel
  await page.locator('.titlebar .icon-btn[title="均衡器"]').click(); await wait(1200)
  log('EQ panel:', await page.locator('.eq').count(), 'bands:', await page.locator('.eq-band').count(), 'presets:', await page.locator('.eq-preset').count())
  await shot('v012-03-equalizer-release')
  await page.locator('.eq-preset').filter({ hasText: '重低音' }).click(); await wait(600)
  log('eq backend:', JSON.stringify(await inv('eq_get')))
  await page.locator('.eq .icon-btn').click(); await wait(400)
  // update check
  const upd = await inv('check_update'); log('update check: current=', upd.current, 'latest=', upd.latest, 'hasUpdate=', upd.hasUpdate, 'err=', upd.error ?? '')
  // desktop lyrics: play a NetEase song first
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(3000)
  await page.locator('.subtab').filter({ hasText: '官方榜单' }).click(); await wait(1000)
  await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await wait(4000)
  await page.locator('.ne-view .list-card .trow').nth(1).dblclick(); await wait(5500)
  log('audio:', JSON.stringify(await inv('audio_status')))
  await page.locator('.playerbar .cover').click(); await wait(3500)
  log('now stage:', await page.locator('.now-playing').isVisible(), 'lyric lines:', await page.locator('.lyric-line').count(), 'ticker:', await page.locator('.lyric-ticker').innerText().catch(() => '(none)'))
  await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(4000)
  log('lyrics window state:', await inv('lyrics_window_state'))
  const pages = ctx.pages()
  log('pages:', pages.map(p => p.url()))
  const lyr = pages.find(p => p.url().includes('lyrics=1') || p.url().includes('desktop-lyrics'))
  if (lyr) { log('lyrics body:', (await lyr.locator('body').innerText()).replace(/\n+/g, ' | ').slice(0, 180)); await lyr.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v012-07-desktop-lyrics.png' }).catch(e => log('lyr shot err', e.message.slice(0, 100))) }
  await shot('v012-06-nowplaying-desktoplyrics-release')
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
process.exit(0)
