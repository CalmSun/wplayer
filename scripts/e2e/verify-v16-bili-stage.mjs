import { chromium } from 'playwright-core'
import fs from 'fs'
const out = (s) => fs.appendFileSync('C:/wplayer/target/v16rel3.out', s + '\n')
const log = (...a) => out(a.join(' '))
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const page = browser.contexts()[0].pages().find(p => p.url().includes('tauri.localhost'))
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args])
const wait = (ms) => new Promise(r => setTimeout(r, ms))
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
try {
  const first = page.locator('.bili-view .card .art').first()
  log('art count:', await first.count())
  await first.click({ force: true })
  await wait(8000)
  log('video stage:', await page.locator('.video-stage').count(), 'title:', await page.locator('.vs-name').innerText().catch(() => ''))
  log('buttons in stage:', (await page.locator('.video-stage .vs-top-actions button').allInnerTexts().catch(() => [])).map(t => t.trim()).join(' | ').slice(0, 300))
  const coins = page.locator('.video-stage button', { hasText: '投币' })
  log('coin btn:', await coins.count(), 'later btn:', await page.locator('.video-stage button', { hasText: '稍后再看' }).count(), 'fav btn:', await page.locator('.video-stage button', { hasText: '收藏' }).count())
  if (await coins.count()) { const b = coins.first(); await b.click({ force: true }); await wait(600); log('coin pop:', await page.locator('.coin-pop').count(), (await page.locator('.coin-pop').innerText().catch(() => '')).replace(/\s+/g, ' ')) }
  await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-release-bilibili-video.png' }).catch(() => {})
  // open comments and check drawer & overlay state via DOM
  const commBtn = page.locator('.video-stage button', { hasText: '评论' }).first()
  if (await commBtn.count()) { await commBtn.click({ force: true }); await wait(5000); log('comments drawer:', await page.locator('.cmb').count(), 'items:', await page.locator('.cmb-item, .cmb-reply').count(), 'first like button:', await page.locator('.cmb .cmb-act').count()) ; await page.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v016-release-bilibili-comments.png' }).catch(() => {}) }
  log('errors:', JSON.stringify(errors.slice(0, 5)))
} catch (e) { log('ERR', String(e.message).slice(0, 400)) }
await browser.close().catch(() => {})
process.exit(0)
