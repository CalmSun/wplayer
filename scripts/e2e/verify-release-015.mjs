import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v15rel.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 160)) })
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2500)
  log('version:', (await inv('app_info')).version, 'mpv:', await inv('mpv_available'))
  // play local demo video
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('本地曲库')); if (el) el.click() })
  await wait(2500)
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('button, .tab, .pill, .chip, .seg-btn, [role=tab]')).find(e => /^视频/.test(e.textContent.trim())); if (el) el.click() })
  await wait(1500)
  await page.evaluate(() => { const cards = Array.from(document.querySelectorAll('.video-card')); const c = cards.find(e => e.textContent.includes('极光演示片段')); if (c) c.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })) })
  await wait(5000)
  let st = await inv('mpv_state'); log('local video:', JSON.stringify({ active: st.active, pos: st.positionMs, hw: st.hwdec, w: st.videoW, h: st.videoH, dropped: st.droppedFrames }))
  // open comments drawer over video (NetEase) via event
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: 2729390570, title: '伞', subtitle: '江辰' } })))
  await wait(4500)
  const items = await page.locator('.cmb-item').count()
  const z = await page.locator('.cmb-backdrop').evaluate(e => getComputedStyle(e).zIndex).catch(() => 'n/a')
  const box = await page.locator('.cmb').boundingBox().catch(() => null)
  log('comments over video: drawer=', await page.locator('.cmb').count(), 'items=', items, 'z=', z, 'box=', JSON.stringify(box))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v015-release-comments-over-video.png' }).catch(() => {})
  const st2 = await inv('mpv_state'); log('mpv still playing while drawer open:', st2.active, st2.positionMs)
  // close drawer and ensure video returns
  await page.locator('.cmb-head .icon-btn').last().click({ force: true }); await wait(1200)
  log('drawer closed:', await page.locator('.cmb').count())
  // NetEase view tabs
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('网易云音乐')); if (el) el.click() })
  await wait(3000)
  const neTabs = await page.locator('.ne-view .subtab').allInnerTexts(); log('ne tabs:', neTabs.map(t => t.trim()).join(' | '))
  // Bilibili filters
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('哔哩哔哩')); if (el) el.click() })
  await wait(3500)
  log('bili filters:', await page.locator('.search-filters select').count(), 'subtab count:', await page.locator('.subtab').count())
  // new backend cmds
  const r1 = await inv('bili_search_filtered', { keyword: '音乐', limit: 4, page: 1, order: 'click', duration: 1 }); log('bili search filtered:', Array.isArray(r1) ? r1.length : 'ERR')
  const r2 = await inv('ne_user_detail', { uid: 1 }); log('ne user detail code:', r2?.code)
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
