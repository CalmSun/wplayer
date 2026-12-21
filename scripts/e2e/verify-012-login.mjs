import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
try {
  await page.waitForTimeout(3000)
  log('url:', page.url(), 'title:', await page.title())
  // 1) NetEase page login button opens modal
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click()
  await page.waitForTimeout(3000)
  const loginBtn = page.locator('.ne-view .page-head .btn.primary')
  log('ne login btn text:', await loginBtn.innerText().catch(() => '(none)'))
  await loginBtn.click()
  await page.waitForTimeout(3500)
  log('modal after NE login click:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr:', await page.locator('.login .qr-box img').count())
  await shot('v012-01-login-netease')
  await page.locator('.login .close-btn').click(); await page.waitForTimeout(400)
  // 2) Bilibili page login button opens modal
  await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click()
  await page.waitForTimeout(3000)
  const biliLogin = page.locator('.bili-view .page-head .btn.primary')
  log('bili login btn text:', await biliLogin.innerText().catch(() => '(none)'))
  await biliLogin.click()
  await page.waitForTimeout(3500)
  log('modal after BILI login click:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr:', await page.locator('.login .qr-box img').count(), 'err:', await page.locator('.login .error').innerText().catch(() => '(none)'))
  await shot('v012-02-login-bilibili')
  await page.locator('.login .close-btn').click(); await page.waitForTimeout(400)
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
