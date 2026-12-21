import { chromium } from 'playwright-core'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9223')
const ctx = browser.contexts()[0]
const pages = ctx.pages()
console.log('pages:', pages.map(p => p.url()))
const main = pages.find(p => p.url().includes('localhost:1420'))
const lyr = pages.find(p => p.url().includes('desktop-lyrics'))
if (lyr) {
  console.log('lyrics url:', lyr.url(), 'body:', (await lyr.locator('body').innerText()).slice(0, 200).replace(/\n+/g, ' | '))
  await lyr.setViewportSize({ width: 920, height: 170 }).catch(() => {})
  await lyr.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v012-07-desktop-lyrics.png' }).catch(e => console.log('shot err', e.message.slice(0, 100)))
} else console.log('lyrics page not found')
if (main) {
  console.log('main body excerpt:', (await main.locator('.playerbar').innerText()).replace(/\n+/g, ' | ').slice(0, 120))
  await main.screenshot({ path: 'C:\\wplayer\\docs\\shots\\v012-06-main-nowplaying.png' })
}
await browser.close()
