import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v13bili.out', s + '\n')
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
  // go back to pages if on now stage
  const back = page.locator('.now-playing .back-btn, .np-head button').first()
  if (await page.locator('.now-playing').count()) { await page.locator('.now-playing button').first().click().catch(() => {}); await wait(800) }
  await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click(); await wait(4500)
  log('bili view:', await page.locator('.bili-view, .bili').count(), 'hash:', await page.evaluate(() => location.hash))
  const cards = await page.locator('.media-card').count(); log('cards:', cards)
  // QR generate/poll probe via invoke (no scan)
  const qr = await inv('bili_qr_generate'); log('bili qr key len:', qr.key?.length, 'url ok:', qr.url?.startsWith('https://'))
  const poll = await inv('bili_qr_poll', { key: qr.key }); log('bili poll waiting:', poll.code, poll.message, 'loggedIn=', poll.loggedIn)
  const nav = await inv('bili_nav'); log('bili nav loggedIn:', nav.loggedIn, 'uname:', nav.uname || '(none)')
  // open first popular video
  if (cards) {
    await page.locator('.media-card').first().click(); await wait(7000)
    const info = await page.evaluate(() => { const v = document.querySelector('.video-stage video, video'); return v ? { src: (v.src || '').slice(0, 70), rs: v.readyState, paused: v.paused, t: v.currentTime, dur: v.duration, w: v.videoWidth, h: v.videoHeight, q: v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null } : null })
    log('video:', JSON.stringify(info))
    log('stage visible:', await page.locator('.video-stage').isVisible().catch(() => false))
    const p = await page.evaluate(() => ({ stage: document.querySelector('.video-stage') ? 'present' : 'absent' }))
    log('dom:', JSON.stringify(p))
    // read quality options from store via localStorage? just wait for danmaku count
    await wait(4000)
    const info2 = await page.evaluate(() => { const v = document.querySelector('video'); return v ? { t: v.currentTime, paused: v.paused, rs: v.readyState, q: v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null } : null })
    log('video after 4s:', JSON.stringify(info2))
  }
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
