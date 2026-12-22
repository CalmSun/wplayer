import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v17rel.out', s + '\n')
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
  log('release version:', (await inv('app_info')).version)
  log('download dir cmd:', (await inv('ne_download_dir_get')).slice(-30), '| pick_folder exists:', typeof (await inv('ping')) === 'string')
  const rec = await inv('ne_recommended'); log('recommended:', rec.length, 'with covers:', rec.filter(p => p.coverUrl).length)
  log('rcmd:', (await inv('bili_rcmd', { limit: 12 })).length)
  log('history:', (await inv('bili_history', { cursor: 0 })).length, '| dynamic:', (await inv('bili_dynamic')).length, '| user videos:', (await inv('bili_user_videos', { mid: 1120922235, page: 1 })).length)
  const latest = await inv('ne_comments_latest', { id: 2163210456, limit: 10, offset: 0, beforeTime: 0 }); log('latest comments:', latest.comments?.length, 'first times:', latest.comments?.slice(0, 3).map(c => new Date(c.timeMs).toISOString().slice(11, 16)).join(','))
  // home page images
  await wait(2500)
  log('home recommended images loaded:', await page.locator('.home-view .card img').count(), 'ticker:', await page.locator('.lyric-ticker').count(), 'mini lyric:', await page.locator('.mini-lyric').count())
  await page.screenshot({ path: 'C:\\\\wplayer\\\\docs\\\\shots\\\\v017-release-home.png' }).catch(() => {})
  // open netease, playlist, play, seek
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('网易云音乐')); if (el) el.click() }) ; await wait(4000)
  const sub = page.locator('.ne-view .subtab').filter({ hasText: '热歌榜' }); if (await sub.count()) await sub.first().click({ force: true }); await wait(5000)
  log('playlist rows:', await page.locator('.ne-view .trow').count(), 'loadMore:', (await page.locator('.ne-view .load-more-row').innerText().catch(() => '')).replace(/\s+/g, ' ').slice(0, 40), 'bulk button:', await page.locator('.ne-view button', { hasText: '批量下载（含歌词）' }).count(), 'header download-current button:', await page.locator('.ne-view .page-head button', { hasText: '下载当前歌曲' }).count(), 'latest comments button:', await page.locator('.ne-view .page-head button', { hasText: '最新评论' }).count(), 'row download buttons:', await page.locator('.ne-view .trow button[title="下载这首歌（同时保存歌词）"]').count())
  await page.locator('.ne-view .trow .idx').first().click({ force: true }); await wait(5000)
  const st = await inv('audio_status'); log('playing:', st.state, Math.round(st.positionMs), st.durationMs)
  const box = await page.locator('.playerbar .seek').first().boundingBox()
  if (box && st.state === 'playing') {
    for (const r of [0.6, 0.3, 0.8]) { await page.mouse.click(box.x + box.width * r, box.y + box.height / 2); await wait(2200); const a = await inv('audio_status'); log('release seek', r, '->', Math.round(a.positionMs), 'expected ~', Math.round(st.durationMs * r), a.state) }
    await page.locator('.playerbar .cover').click({ force: true }); await wait(1200)
    log('now playing progress bars:', await page.locator('.np-progress').count(), 'disc:', await page.evaluate(() => document.querySelector('.disc')?.style.transform || ''))
    await page.screenshot({ path: 'C:\\\\wplayer\\\\docs\\\\shots\\\\v017-release-now-playing.png' }).catch(() => {})
  }
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('ERR', String(e.message).slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
