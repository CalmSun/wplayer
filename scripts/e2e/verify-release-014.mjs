import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14rel.out', s + '\n')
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
  log('version:', (await inv('app_info')).version)
  log('mpv available:', await inv('mpv_available'))
  // QR login desktop flow
  const s = await inv('ne_qr_key'); log('qr key len:', s.key?.length, 'url ok:', s.url === 'https://music.163.com/login?codekey=' + s.key)
  const c = await inv('ne_qr_check', { key: s.key }); log('qr check:', c.code, c.message, 'loggedIn=', c.loggedIn)
  // open local video through UI
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('.sidebar .nav-item')).find(e => e.textContent.includes('本地曲库')); if (el) el.click() })
  await wait(2500)
  await page.evaluate(() => { const el = Array.from(document.querySelectorAll('button, .tab, .pill, .chip, .seg-btn, [role=tab]')).find(e => /^视频/.test(e.textContent.trim())); if (el) el.click() })
  await wait(1500)
  const clicked = await page.evaluate(() => { const cards = Array.from(document.querySelectorAll('.video-card')); const c = cards.find(e => e.textContent.includes('极光演示片段')); if (!c) return 'not found'; c.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return 'clicked' })
  log('demo click:', clicked)
  await wait(5000)
  let st = await inv('mpv_state'); log('demo mpv:', JSON.stringify({ pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps, paused: st.paused }))
  const stat = await page.evaluate(() => (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '))
  log('statline:', stat)
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-release-mpv-demo.png' }).catch((e) => log('shot err', e.message.slice(0, 60)))
  // now play the generated 4K HEVC clip directly through the engine
  await inv('mpv_stop'); await wait(1000)
  const t0 = Date.now()
  st = await inv('mpv_open', { url: 'C:\\wplayer\\target\\testmedia\\test-4k-hevc.mp4', startMs: 0, paused: false, audioOnly: false, title: '4K HEVC' })
  log('4K open took', Date.now() - t0, 'ms')
  await wait(5000)
  const samples = []
  for (let i = 0; i < 10; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames); await wait(1000) }
  st = await inv('mpv_state'); log('4K final:', JSON.stringify({ pos: st.positionMs, dur: st.durationMs, hw: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, dropped: st.droppedFrames, fps: st.fps }))
  log('4K samples pos:dropped:', samples.join(' '))
  await inv('mpv_stop')
  // desktop lyrics still works?
  log('lyrics debug:', JSON.stringify(await inv('lyrics_window_debug')))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
