import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v16rel.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2500)
  log('version:', (await inv('app_info')).version, 'mpv:', await inv('mpv_available'))
  const acc = await inv('ne_account'); log('account:', acc?.nickname, acc?.uid)
  const cloudAll = await inv('ne_cloud_all'); log('cloud_all:', Array.isArray(cloudAll) ? cloudAll.length : 'ERR', cloudAll[0]?.item?.title)
  const intel = await inv('ne_intelligence', { songId: 2729390570, playlistId: 0 }); log('intelligence auto:', intel.length, intel[0]?.title)
  // NetEase view: account -> liked -> heart button
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('网易云音乐')); if (el) el.click() })
  await wait(4500)
  log('ne tabs:', (await page.locator('.ne-view .subtab').allInnerTexts()).map(t => t.trim()).join(' | '))
  await page.locator('.ne-view .subtab', { hasText: '我的音乐' }).click()
  await wait(7000)
  log('my music: rows=', await page.locator('.ne-view .trow').count(), 'liked header=', await page.locator('.ne-view h2', { hasText: '我喜欢的音乐' }).count())
  const cards = page.locator('.ne-view .card-grid .media-card, .ne-view .card-grid .card')
  log('my playlist cards:', await cards.count())
  if (await cards.count()) { await cards.first().click({ force: true }); await wait(5000) }
  log('playlist tracks:', await page.locator('.ne-view .trow').count(), 'heart btn:', await page.locator('.ne-view button', { hasText: '心动模式' }).count())
  const heartBtn = page.locator('.ne-view button', { hasText: '心动模式' }).first()
  if (await heartBtn.count()) { await heartBtn.click({ force: true }); await wait(8000) }
  const st = await inv('audio_status'); log('after heart: audio state=', JSON.stringify({ state: st.state, pos: st.positionMs, dur: st.durationMs, track: st.trackId }))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-release-heartbeat.png' }).catch(() => {})
  await page.locator('.ne-view .subtab', { hasText: '音乐云盘' }).click()
  await wait(9000)
  log('cloud view: rows=', await page.locator('.ne-view .trow').count(), 'head=', (await page.locator('.ne-view .section-head .muted').allInnerTexts()).join(',').slice(0, 60))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-release-cloud.png' }).catch(() => {})
  // Bilibili video stage buttons: open a video from popular via UI
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('哔哩哔哩')); if (el) el.click() })
  await wait(5000)
  log('bili subtabs:', await page.locator('.bili-view .subtab').count(), 'cards:', await page.locator('.bili-view .video-card, .bili-view .media-card').count())
  const first = page.locator('.bili-view .video-card, .bili-view .media-card').first()
  if (await first.count()) { await first.locator('.art, .cover').first().click({ force: true, timeout: 5000 }).catch(async () => { await first.click({ force: true }).catch(() => {}) }); await wait(7000) }
  log('video stage visible:', await page.locator('.video-stage').count(), 'coins buttons:', await page.locator('.video-stage button', { hasText: '投币' }).count(), 'later buttons:', await page.locator('.video-stage button', { hasText: '稍后再看' }).count(), 'fav buttons:', await page.locator('.video-stage button', { hasText: '收藏' }).count())
  const topText = await page.locator('.vs-top-actions').innerText().catch(() => '')
  log('vs-top actions:', topText.replace(/\s+/g, ' ').slice(0, 160))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-release-bilibili-video.png' }).catch(() => {})
  // open coin pop relative to fav panel? only check existence of coin-wrap
  const coinBtn = page.locator('.video-stage .coin-wrap button').first()
  if (await coinBtn.count()) { await coinBtn.click({ force: true }); await wait(700) ; log('coin pop visible:', await page.locator('.coin-pop').count(), 'text:', (await page.locator('.coin-pop').innerText().catch(() => '')).replace(/\s+/g, ' ').slice(0, 60)); await page.locator('.video-stage .vs-top-actions').click({ position: { x: 5, y: 5 }, force: true }).catch(() => {}); }
  // comments drawer while video plays: open from video button and like first comment
  log('errors:', JSON.stringify(errors.slice(0, 10)))
} catch (e) { log('TEST ERROR:', String(e.message).slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
