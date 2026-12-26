import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'
import HomeView from '@/views/HomeView.vue'

const routes: RouteRecordRaw[] = [
  { path: '/', name: 'home', component: HomeView },
  { path: '/local', name: 'local', component: () => import('@/views/LocalView.vue') },
  { path: '/netease', name: 'netease', component: () => import('@/views/NeteaseView.vue') },
  { path: '/bilibili', name: 'bilibili', component: () => import('@/views/BilibiliView.vue') },
  { path: '/bangumi', name: 'bangumi', component: () => import('@/views/BangumiView.vue') },
  { path: '/playlists', name: 'playlists', component: () => import('@/views/PlaylistsView.vue') },
  { path: '/search', name: 'search', component: () => import('@/views/SearchView.vue') },
  { path: '/settings', name: 'settings', component: () => import('@/views/SettingsView.vue') },
  { path: '/playlist/:id', name: 'playlist-detail', component: () => import('@/views/PlaylistDetailView.vue') },
  { path: '/desktop-lyrics', name: 'desktop-lyrics', component: () => import('@/views/DesktopLyrics.vue') },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]
export const router = createRouter({ history: createWebHashHistory(), routes })
export default router