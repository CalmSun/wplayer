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
  // reload for clean state
  await page.reload({ waitUntil: 'domcontentloaded' })
  await page.waitForTimeout(4500)
  // Bilibili popular card comment button (hover first card)
  await page.locator('.sidebar .nav-item').filter({ hasText: '哔哩哔哩' }).click()
  await page.waitForTimeout(3500)
  const card = page.locator('.bili-view .card').first()
  await card.hover(); await page.waitForTimeout(300)
  log('card title:', await card.locator('.compact-title').innerText())
  await card.locator('.mini-orb[title="查看评论"]').click()
  await page.waitForTimeout(5000)
  log('comments drawer visible:', await page.locator('.cmb').count(), 'header:', (await page.locator('.cmb-head').innerText().catch(() => '')).replace(/\n+/g, ' | ').slice(0, 140))
  log('comment items:', await page.locator('.cmb-item').count(), 'first:', (await page.locator('.cmb-item .cmb-text').first().innerText().catch(() => '')).slice(0, 60))
  await shot('v012-04-bili-comments')
  // switch to 最新
  const latest = page.locator('.cmb-tab').filter({ hasText: '最新' })
  if (await latest.count()) { await latest.click(); await page.waitForTimeout(3000); log('latest items:', await page.locator('.cmb-item').count()) }
  // close drawer
  await page.locator('.cmb .cmb-head .icon-btn').last().click(); await page.waitForTimeout(500)
  // NetEase: open page, click comments on first hot song row? Use hot list from home: go home, wait, hover row "两难" -> click comments
  await page.locator('.sidebar .nav-item').filter({ hasText: '网易云音乐' }).click(); await page.waitForTimeout(3500)
  // use playlist tracks: click comment icon in first track row
  const row = page.locator('.ne-view .list-card .trow').first()
  log('ne row:', (await row.locator('.ttitle').innerText().catch(() => '(none)')).replace(/\n+/g, ' '))
  await row.hover(); await page.waitForTimeout(300)
  await row.locator('.icon-btn[title="查看评论"]').click()
  await page.waitForTimeout(5000)
  log('NE comments drawer visible:', await page.locator('.cmb').count(), 'header:', (await page.locator('.cmb-head').innerText().catch(() => '')).replace(/\n+/g, ' | ').slice(0, 140))
  log('NE hot items:', await page.locator('.cmb-item.hot').count(), 'all items:', await page.locator('.cmb-item').count())
  log('first hot:', (await page.locator('.cmb-item.hot .cmb-text').first().innerText().catch(() => '(none)')).slice(0, 60))
  await shot('v012-05-netease-comments')
  log('errors:', JSON.stringify(errors.slice(0, 8)))
} catch (e) { log('TEST ERROR:', e.message.slice(0, 400)) }
await browser.close()
