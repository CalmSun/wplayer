import { ref } from 'vue'
import type { MediaItem } from '@/api'

// Request the "add to playlist" picker from any track row/card. The host owns the modal;
// the target can be local NPlayer playlists, not a queue mutation.
export const playlistPickItem = ref<MediaItem | null>(null)
export function openPlaylistPicker(item: MediaItem) { playlistPickItem.value = item }
export function closePlaylistPicker() { playlistPickItem.value = null }
