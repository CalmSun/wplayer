import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v14login.out', s + '\n')
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages().find(p => p.url().includes('localhost:1420'))
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
const log = (...a) => out(a.join(' '))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2000)
  log('version:', (await inv('app_info')).version)
  // direct invoke test of desktop QR flow
  const s = await inv('ne_qr_key'); log('qr key len:', s.key?.length)
  const c = await inv('ne_qr_check', { key: s.key }); log('qr check:', c.code, c.message, 'loggedIn=', c.loggedIn)
  // UI flow
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(2500)
  await page.locator('.ne-view button').filter({ hasText: '扫码 / 手机登录' }).click(); await wait(2500)
  log('modal visible:', await page.locator('.login').isVisible())
  log('mode buttons:', (await page.locator('.login .mode').allInnerTexts()).join(' | '))
  log('status:', (await page.locator('.login .status').innerText()).replace(/\s+/g, ' '))
  // switch to cookie tab
  await page.locator('.login .mode').filter({ hasText: 'Cookie 导入' }).click(); await wait(1200)
  log('cookie area visible:', await page.locator('.cookie-area').isVisible(), 'textarea count:', await page.locator('.cookie-input').count())
  // try invalid cookie
  await page.locator('.cookie-input').fill('MUSIC_U=invalid-test-cookie; __csrf=abc')
  await page.locator('.cookie-area .btn.primary').click(); await wait(6000)
  log('cookie msg after invalid import:', (await page.locator('.cookie-area .error').innerText().catch(() => '(none)')).replace(/\s+/g, ' ').slice(0, 160))
  log('still logged out:', await page.locator('.login .already').count() === 0)
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-login-cookie-import.png' }).catch(() => {})
  // switch back to QR tab
  await page.locator('.login .mode').filter({ hasText: '扫码登录' }).click(); await wait(3500)
  log('status after back to QR:', (await page.locator('.login .status').innerText()).replace(/\s+/g, ' '))
  log('qr img present:', await page.locator('.qr-box img').count())
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v014-login-qr.png' }).catch(() => {})
  log('errors:', JSON.stringify(errors.slice(0, 6)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
