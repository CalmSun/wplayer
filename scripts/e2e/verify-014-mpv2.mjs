import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv3.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(1500)
  log('mpv available:', await inv('mpv_available'))
  // Direct open test with demo mp4 first (bypass UI)
  const t0 = Date.now()
  let st = await inv('mpv_open', { url: 'C:\\wplayer\\demo-media\\library\\极光演示片段.mp4', startMs: 0, paused: false, audioOnly: false, title: 'demo' })
  log('open returned in', Date.now() - t0, 'ms:', JSON.stringify(st))
  await wait(4000)
  st = await inv('mpv_state'); log('state after 4s:', JSON.stringify(st))
  log('main still responsive:', await page.evaluate(() => location.hash))
  log('errors:', JSON.stringify(errors.slice(0, 6)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
