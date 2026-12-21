import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v13live.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2000)
  log('version:', (await inv('app_info')).version)
  // NetEase: open chart and play
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(3500)
  log('netease view visible:', await page.locator('.ne-view').isVisible().catch(() => false))
  const tabs = await page.locator('.ne-view .subtab, .ne-view .tab, .ne-view button').allInnerTexts().catch(() => [])
  log('netease buttons sample:', tabs.slice(0, 14).map(t => t.trim().replace(/\s+/g, ' ')).join(' | '))
  // try clicking chart tab
  const chartTab = page.locator('.ne-view .subtab').filter({ hasText: '官方榜单' })
  if (await chartTab.count()) { await chartTab.click(); await wait(1200) }
  const charts = await page.locator('.chart-row').allInnerTexts().catch(() => [])
  log('charts:', charts.slice(0, 6).map(t => t.trim().replace(/\s+/g, ' ').slice(0, 30)).join(' | '))
  if (await page.locator('.chart-row').count()) {
    await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await wait(4500)
    const rows = await page.locator('.ne-view .trow').count()
    log('chart rows:', rows)
    const firstTitles = await page.locator('.ne-view .trow').allInnerTexts().catch(() => [])
    log('first rows:', firstTitles.slice(0, 4).map(t => t.trim().replace(/\s+/g, ' ').slice(0, 40)).join(' || '))
    await page.locator('.ne-view .trow').nth(1).dblclick(); await wait(7000)
    const st = await inv('audio_status'); log('audio after play:', JSON.stringify(st))
    log('cache get:', await inv('audio_cache_get', { trackId: st.trackId || 'ne:2729390570', ext: 'mp3' }))
    // sample positions and spectrum over 3 seconds
    const samples = []
    for (let i = 0; i < 9; i++) { const s = await inv('audio_status'); const spec = await inv('audio_spectrum'); samples.push({ t: Date.now(), pos: s.positionMs, state: s.state, nz: spec.filter(v => v > 0.01).length }); await wait(350) }
    const t0 = samples[0].t
    log('samples:', samples.map(x => ((x.t - t0) + ':' + x.pos + '/' + x.state + '/nz' + x.nz)).join(' '))
    log('deltas:', samples.slice(1).map((x, i) => x.pos - samples[i].pos).join(','))
    // lyrics
    const ticker = await page.locator('.lyric-ticker').innerText().catch(() => '(none)')
    log('ticker:', ticker.replace(/\s+/g, ' ').slice(0, 80))
    await page.locator('.playerbar .cover').click(); await wait(2500)
    const active = await page.locator('.lyric-line.active').innerText().catch(() => '(none)')
    const lineCount = await page.locator('.lyric-line').count()
    log('now stage:', await page.locator('.now-playing').isVisible(), 'lines:', lineCount, 'active:', active.replace(/\s+/g, ' ').slice(0, 80))
    // desktop lyrics
    await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(3500)
    log('lyrics state:', await inv('lyrics_window_state'), JSON.stringify(await inv('lyrics_window_debug')))
    const lyr = ctx.pages().find(p => p.url().includes('lyrics=1'))
    if (lyr) log('lyrics window text:', (await lyr.locator('body').innerText()).replace(/\s+/g, ' ').slice(0, 160))
    // close desktop lyrics again
    await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(1200)
    log('lyrics state after close:', await inv('lyrics_window_state'))
    await page.locator('.now-playing .back-btn, .now-playing .pill-btn').filter({ hasText: /返回|首页|声场/ }).first().click().catch(() => {})
    log('hash:', await page.evaluate(() => location.hash))
  }
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
