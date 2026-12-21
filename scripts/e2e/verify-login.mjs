import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
try {
  // Direct backend checks
  const neKey = await inv('ne_qr_key'); log('ne_qr_key:', JSON.stringify(neKey))
  const neCheck = await inv('ne_qr_check', { key: neKey.key }); log('ne_qr_check (unscanned):', JSON.stringify(neCheck))
  const biKey = await inv('bili_qr_generate'); log('bili_qr_generate:', JSON.stringify(biKey).slice(0, 140))
  const biPoll = await inv('bili_qr_poll', { key: biKey.key }); log('bili_qr_poll (unscanned):', JSON.stringify(biPoll))
  // Open login modal from titlebar NetEase button
  await page.locator('.titlebar .acct').first().click()
  await page.waitForTimeout(3500)
  log('modal visible:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'))
  log('qr img present:', await page.locator('.login .qr-box img').count())
  await shot('v011-09-login-netease-qr')
  // Switch to bilibili tab
  await page.locator('.login .tab').filter({ hasText: '哔哩哔哩' }).click()
  await page.waitForTimeout(3500)
  log('bili tab status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr img:', await page.locator('.login .qr-box img').count())
  await shot('v011-10-login-bili-qr')
  // wait a poll cycle to make sure poll doesn't crash and status stays waiting
  await page.waitForTimeout(4000)
  log('bili tab status after poll:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'error:', await page.locator('.login .error').innerText().catch(() => '(none)'))
  // close modal
  await page.locator('.login .close-btn').click()
  await page.waitForTimeout(400)
  // Test logout API clears state
  log('ne_account before logout:', JSON.stringify(await inv('ne_account')))
  await inv('ne_logout'); log('ne_account after logout:', JSON.stringify(await inv('ne_account')))
  await inv('bili_logout'); log('bili_nav after logout:', JSON.stringify(await inv('bili_nav')))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
log('errors:', JSON.stringify(errors.slice(0, 8), null, 2))
await browser.close()
