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
  await page.waitForTimeout(1500)
  // currently on bilibili page. Check nav state
  log('bili nav:', JSON.stringify(await inv('bili_nav')))
  // If logged in, log out via account chip to test logout & login button
  const chip = page.locator('.bili-view .account-chip')
  if (await chip.count()) { log('logged-in chip:', (await chip.innerText()).replace(/\n+/g, ' ')); await chip.locator('button').click(); await page.waitForTimeout(1800); log('after logout bili nav:', JSON.stringify(await inv('bili_nav'))) }
  const biliLogin = page.locator('.bili-view .page-head .btn.primary')
  log('bili login btn text:', await biliLogin.innerText().catch(() => '(none)'))
  await biliLogin.click()
  await page.waitForTimeout(3500)
  log('modal after BILI login click:', await page.locator('.login').count(), 'status:', await page.locator('.login .status').innerText().catch(() => '(none)'), 'qr:', await page.locator('.login .qr-box img').count(), 'err:', await page.locator('.login .error').innerText().catch(() => '(none)'))
  await shot('v012-02-login-bilibili')
  await page.locator('.login .close-btn').click(); await page.waitForTimeout(400)
  // test EQ panel open via titlebar button
  await page.locator('.titlebar .icon-btn[title="均衡器"]').click()
  await page.waitForTimeout(1200)
  log('eq panel visible:', await page.locator('.eq').count(), 'bands:', await page.locator('.eq-band').count())
  await shot('v012-03-equalizer')
  // choose preset 重低音 and check backend state
  await page.locator('.eq-preset').filter({ hasText: '重低音' }).click()
  await page.waitForTimeout(500)
  log('eq backend:', JSON.stringify(await inv('eq_get')))
  await page.locator('.eq .icon-btn').click(); await page.waitForTimeout(300)
  // test update check
  log('update check:', JSON.stringify(await inv('check_update')))
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 500)) }
await browser.close()
