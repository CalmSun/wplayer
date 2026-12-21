import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 200)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
try {
  await page.waitForTimeout(1000)
  await page.locator('.subtab').filter({ hasText: '官方榜单' }).click(); await page.waitForTimeout(1200)
  await page.locator('.chart-row').filter({ hasText: '云音乐热歌榜' }).first().click(); await page.waitForTimeout(4500)
  const row = page.locator('.ne-view .list-card .trow').first()
  log('ne row:', (await row.locator('.ttitle').innerText().catch(() => '(none)')).replace(/\n+/g, ' '), 'rows:', await page.locator('.ne-view .list-card .trow').count())
  await row.hover(); await page.waitForTimeout(300)
  await row.locator('.icon-btn[title="查看评论"]').click()
  await page.waitForTimeout(6000)
  log('NE comments drawer:', await page.locator('.cmb').count(), 'header:', (await page.locator('.cmb-head').innerText().catch(() => '')).replace(/\n+/g, ' | ').slice(0, 160))
  log('hot:', await page.locator('.cmb-item.hot').count(), 'all:', await page.locator('.cmb-item').count())
  log('first hot:', (await page.locator('.cmb-item.hot .cmb-text').first().innerText().catch(() => '(none)')).slice(0, 60))
  await shot('v012-05-netease-comments')
  // load more
  const moreBtn = page.locator('.cmb-more .btn')
  if (await moreBtn.count()) { const before = await page.locator('.cmb-item').count(); await moreBtn.click(); await page.waitForTimeout(3500); log('after load more items:', before, '->', await page.locator('.cmb-item').count()) }
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
