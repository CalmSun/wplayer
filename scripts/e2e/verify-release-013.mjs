import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v13rel.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('tauri.localhost'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2500)
  log('version:', (await inv('app_info')).version)
  // QR login flow probe
  const s = await inv('ne_qr_key'); log('qr key len:', s.key?.length, 'url ok:', s.url === 'https://music.163.com/login?codekey=' + s.key)
  const c = await inv('ne_qr_check', { key: s.key }); log('qr check:', c.code, c.message, 'loggedIn=', c.loggedIn, 'account=', c.account?.nickname ?? null)
  log('ne_account:', JSON.stringify(await inv('ne_account')))
  // NetEase playback
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(3500)
  await page.locator('.subtab').filter({ hasText: '官方榜单' }).click(); await wait(1200)
  await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await wait(4500)
  log('rows:', await page.locator('.ne-view .trow').count())
  await page.locator('.ne-view .trow').nth(1).dblclick(); await wait(6500)
  const st = await inv('audio_status'); log('audio after play:', JSON.stringify(st))
  const samples = []
  for (let i = 0; i < 10; i++) { const a = await inv('audio_status'); const spec = await inv('audio_spectrum'); samples.push({ t: Date.now(), pos: a.positionMs, state: a.state, nz: spec.filter(v => v > 0.01).length }); await wait(350) }
  const t0 = samples[0].t
  log('samples:', samples.map(x => ((x.t - t0) + ':' + x.pos + '/' + x.state + '/nz' + x.nz)).join(' '))
  log('deltas:', samples.slice(1).map((x, i) => x.pos - samples[i].pos).join(','))
  log('ticker:', (await page.locator('.lyric-ticker').innerText().catch(() => '(none)')).replace(/\s+/g, ' ').slice(0, 80))
  // Now Playing + desktop lyrics
  await page.locator('.playerbar .cover').click(); await wait(2500)
  log('now stage:', await page.locator('.now-playing').isVisible(), 'lines:', await page.locator('.lyric-line').count(), 'active:', (await page.locator('.lyric-line.active').innerText().catch(() => '(none)')).replace(/\s+/g, ' ').slice(0, 60))
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v013-nowplaying-release.png' }).catch(() => {})
  await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(4000)
  log('lyrics state:', await inv('lyrics_window_state'), JSON.stringify(await inv('lyrics_window_debug')))
  const lyr = ctx.pages().find(p => p.url().includes('lyrics=1'))
  if (lyr) {
    log('lyrics window text:', (await lyr.locator('body').innerText()).replace(/\s+/g, ' ').slice(0, 160))
    await lyr.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v013-desktop-lyrics-release.png' }).catch(e => log('lyr shot err', e.message.slice(0, 80)))
  } else log('lyrics target NOT found in CDP')
  const st2 = await inv('audio_status'); log('audio still playing after lyrics opened:', JSON.stringify(st2))
  // close lyrics
  await page.locator('.now-playing .pill-btn').filter({ hasText: '桌面歌词' }).click(); await wait(1500)
  log('lyrics state after close:', await inv('lyrics_window_state'))
  // EQ
  await page.locator('.titlebar .icon-btn[title="均衡器"]').click().catch(() => {}); await wait(1000)
  log('eq bands:', await page.locator('.eq-band').count(), 'presets:', await page.locator('.eq-preset').count())
  await page.locator('.eq-preset').filter({ hasText: '重低音' }).click().catch(() => {}); await wait(600)
  log('eq backend:', JSON.stringify(await inv('eq_get')))
  // update check
  const upd = await inv('check_update'); log('update:', upd.current, upd.latest, upd.hasUpdate, upd.error ?? '')
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close().catch(() => {})
process.exit(0)
