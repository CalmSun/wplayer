import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv4k.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  // return to pages by clicking the back button in stage, then open the 4K video
  await page.evaluate(() => { const b = document.querySelector('.vs-top .glass-chip'); if (b) b.click() })
  await wait(1500)
  log('after back hash:', await page.evaluate(() => location.hash), 'stage:', await page.evaluate(() => !!document.querySelector('.video-stage')))
  const clicked = await page.evaluate(() => { const cards = Array.from(document.querySelectorAll('.video-card')); const c = cards.find(e => e.textContent.includes('第7期上')); if (!c) return 'not found'; c.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return 'dblclick dispatched' })
  log('click 4K:', clicked)
  await wait(10000)
  let st = await inv('mpv_state'); log('mpv state 4K:', JSON.stringify(st))
  const dom = await page.evaluate(() => ({ stage: !!document.querySelector('.video-stage'), text: (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '), title: (document.querySelector('.vs-name')?.textContent || '') }))
  log('dom:', JSON.stringify(dom))
  const samples = []
  for (let i = 0; i < 12; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(2) + '/' + s.videoW + 'x' + s.videoH); await wait(500) }
  log('samples(pos/dropped/fps/res):', samples.join(' '))
  const st2 = await inv('mpv_state'); log('final:', JSON.stringify({ pos: st2.positionMs, dur: st2.durationMs, dropped: st2.droppedFrames, fps: st2.fps, hwdec: st2.hwdec, vo: st2.vo, w: st2.videoW, h: st2.videoH }))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-mpv-4k.png' }).catch((e) => log('shot err', e.message.slice(0, 60)))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
