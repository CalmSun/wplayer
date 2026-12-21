import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14mpv4k3.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const page = browser.contexts()[0].pages().find(p => p.url().includes('localhost:1420'))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  // stop previous failed load, open the generated 4K clip directly
  await inv('mpv_stop'); await wait(1200)
  const t0 = Date.now()
  let st = await inv('mpv_open', { url: 'C:\\wplayer\\target\\testmedia\\test-4k-hevc.mp4', startMs: 0, paused: false, audioOnly: false, title: '4K HEVC test' })
  out('open took ' + (Date.now() - t0) + 'ms')
  await wait(5000)
  st = await inv('mpv_state'); out('after 5s: ' + JSON.stringify({ pos: st.positionMs, dur: st.durationMs, dropped: st.droppedFrames, fps: st.fps, hwdec: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH, paused: st.paused }))
  const samples = []
  for (let i = 0; i < 12; i++) { const s = await inv('mpv_state'); samples.push(s.positionMs + ':' + s.droppedFrames); await wait(1000) }
  out('samples pos:dropped over 12s: ' + samples.join(' '))
  st = await inv('mpv_state'); out('final: ' + JSON.stringify({ pos: st.positionMs, dur: st.durationMs, dropped: st.droppedFrames, fps: st.fps, hwdec: st.hwdec, vo: st.vo, w: st.videoW, h: st.videoH }))
  // pause/resume/seek
  await inv('mpv_set_pause', { paused: true }); await wait(700); const a = await inv('mpv_state'); await wait(800); const b = await inv('mpv_state'); out('paused stable: ' + a.positionMs + ' -> ' + b.positionMs + ' paused=' + b.paused)
  await inv('mpv_set_pause', { paused: false }); await wait(1200); const c = await inv('mpv_state'); out('resumed: ' + c.positionMs + ' paused=' + c.paused)
  await inv('mpv_seek', { ms: 10000 }); await wait(1200); const d = await inv('mpv_state'); out('seek 10000 -> ' + d.positionMs)
} catch (e) { out('ERR ' + e.message.slice(0, 300)) }
await browser.close().catch(() => {})
process.exit(0)
