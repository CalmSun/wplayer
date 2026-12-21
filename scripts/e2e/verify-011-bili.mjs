import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const page = ctx.pages()[0]
const errors = []
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 220)) })
const shot = (n) => page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\' + n + '.png' })
const log = (...a) => console.log(...a)
const dump = async (label) => { const st = await page.evaluate(() => { const p = document.querySelector('#app').__vue_app__.config.globalProperties.$pinia.state.value.player; return { stage: p.stage, isVideo: !!p.current && p.current.kind === 'video', current: p.current?.title, vs: [...document.querySelectorAll('.video-stage')].map(e => e.style.display), pl: [...document.querySelectorAll('.pages-layer')].map(e => e.style.display) } }); log(label, JSON.stringify(st)) }
// reload to clean state
await page.reload({ waitUntil: 'domcontentloaded' })
await page.waitForTimeout(4500)
log('fresh: url', page.url())
await page.evaluate(() => { location.hash = '#/bilibili' })
await page.waitForTimeout(3000)
const input = page.locator('.bili-view .search-input input')
await input.fill('Never Gonna Give You Up 官方 MV')
await input.press('Enter')
await page.waitForTimeout(3500)
await page.locator('.bili-view .card .art').first().click()
for (let i = 0; i < 12; i++) { await page.waitForTimeout(800); const ok = await page.evaluate(() => { const v = document.querySelector('.vs-video'); return v && v.currentTime > 1.2 && !v.paused }); if (ok) break }
await dump('after click play:')
await page.waitForTimeout(3500)
await page.mouse.move(700, 450); await page.mouse.move(720, 460)
await page.waitForTimeout(400)
await dump('before click quality:')
const chip = page.locator('.vs-ctl-chip').filter({ hasText: /P|流畅|高清|自动|原画/ }).first()
log('chip visible:', await chip.isVisible().catch(() => false), 'text:', await chip.innerText().catch(() => ''))
await chip.click({ timeout: 5000 })
await page.waitForTimeout(700)
await dump('after click quality:')
await shot('v011-06-bili-quality')
log('quality items:', (await page.locator('.pop-panel .pop-item').allInnerTexts()).map(s => s.replace(/\n+/g, ' ')).join(' | '))
log('errors:', JSON.stringify(errors.slice(0, 8), null, 2))
await browser.close()
