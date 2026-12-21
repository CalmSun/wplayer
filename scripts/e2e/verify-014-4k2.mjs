import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv4k2.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const page = browser.contexts()[0].pages().find(p => p.url().includes('localhost:1420'))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  const samples = []
  for (let i = 0; i < 16; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + '/' + s.droppedFrames + '/' + s.fps.toFixed(2) + '/' + s.videoW + 'x' + s.videoH + '/' + s.hwdec); await wait(1000) }
  out('samples:'); samples.forEach(x => out('  ' + x))
  const st = await inv('mpv_state'); out('final: ' + JSON.stringify({ pos: st.positionMs, dur: st.durationMs, dropped: st.droppedFrames, fps: st.fps, hwdec: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, paused: st.paused }))
  const dom = await page.evaluate(() => (document.querySelector('.vs-statline')?.innerText || '').replace(/\s+/g, ' '))
  out('dom statline: ' + dom)
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-mpv-4k.png' }).catch((e) => out('shot err ' + e.message.slice(0, 60)))
} catch (e) { out('ERR ' + e.message.slice(0, 300)) }
await browser.close().catch(() => {})
process.exit(0)
