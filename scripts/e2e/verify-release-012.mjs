import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
page.on('crash', () => console.log('PAGE CRASHED'))
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
try {
  await wait(2000)
  log('version:', (await inv('app_info')).version)
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await wait(3500)
  log('NE page h1:', await page.locator('.pages-layer h1').first().innerText())
  await page.locator('.ne-view .page-head .btn.primary').click(); await wait(3500)
  log('NE login modal:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr:', await page.locator('.login .qr-box img').count())
  await shot('v012-01-login-netease-release')
  await page.locator('.login .close-btn').click(); await wait(800)
  log('after close modal:', await page.locator('.login').count(), 'still NE page:', await page.locator('.pages-layer h1').first().innerText())
  await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click(); await wait(3500)
  log('BILI page h1:', await page.locator('.pages-layer h1').first().innerText())
  const accChip = page.locator('.bili-view .account-chip')
  if (await accChip.count()) { log('bili logged-in chip:', (await accChip.innerText()).replace(/\n+/g, ' ')); await accChip.locator('button').click(); await wait(2000); log('after logout:', JSON.stringify(await inv('bili_nav'))) }
  await page.locator('.bili-view .page-head .btn.primary').click(); await wait(3500)
  log('BILI login modal:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr:', await page.locator('.login .qr-box img').count(), 'err:', await page.locator('.login .error').innerText().catch(() => '(none)'))
  await shot('v012-02-login-bilibili-release')
  await page.locator('.login .close-btn').click(); await wait(900)
  log('after close BILI modal:', await page.locator('.login').count(), 'page h1:', await page.locator('.pages-layer h1').first().innerText())
  const card = page.locator('.bili-view .card').first(); await card.hover(); await wait(400)
  await card.locator('.mini-orb[title="查看评论"]').click(); await wait(5500)
  log('BILI comments drawer:', await page.locator('.cmb').count(), 'items:', await page.locator('.cmb-item').count(), 'header:', (await page.locator('.cmb-head').innerText().catch(() => '')).replace(/\n+/g, ' | ').slice(0, 120))
  await shot('v012-04-bili-comments-release')
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
process.exit(0)
