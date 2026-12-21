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
// close full player if open
await page.keyboard.press('Escape')
await page.waitForTimeout(600)
await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click()
await page.waitForTimeout(4500)
log('NE h1:', await page.locator('h1').first().innerText())
log('NE subtabs:', (await page.locator('.subtabs').innerText()).replace(/\n+/g, ' '))
log('NE body excerpt:', (await page.locator('.ne-view').innerText()).slice(0, 500).replace(/\n+/g, ' | '))
await shot('real-07-netease-discover')
// charts tab
await page.locator('.subtab').filter({ hasText: '官方榜单' }).click()
await page.waitForTimeout(900)
await shot('real-08-netease-charts')
// open hot playlist detail via subtab (active playlist) 
const plTab = page.locator('.subtab').filter({ hasText: '热歌榜' })
if (await plTab.count()) { await plTab.first().click(); await page.waitForTimeout(1500) } else {
  await page.locator('.chart-row').first().click(); await page.waitForTimeout(2500)
}
log('NE playlist title:', await page.locator('.pl-info h2').innerText().catch(() => '(none)'))
log('NE playlist tracks:', await page.locator('.trow').count())
await shot('real-09-netease-playlist')
log('errors:', JSON.stringify(errors.slice(0, 10), null, 2))
await browser.close()
