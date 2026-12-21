import '@fontsource-variable/outfit'
import '@fontsource-variable/space-grotesk'
import './styles/tokens.css'
import './styles/base.css'
import { createApp, defineComponent, h } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import DesktopLyrics from './views/DesktopLyrics.vue'
import router from './router'

const label = (window as any).__TAURI_INTERNALS__?.metadata?.currentWindow?.label
const isLyricsWindow = label === 'lyrics' || location.hash.startsWith('#/desktop-lyrics') || location.search.includes('lyrics=1')
if (isLyricsWindow) { document.documentElement.classList.add('lyrics-window'); document.documentElement.dataset.theme = 'dark' }
const app = createApp(isLyricsWindow ? DesktopLyrics : App)
app.use(createPinia())
if (!isLyricsWindow) app.use(router)
app.mount('#app')