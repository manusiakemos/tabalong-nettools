import { platform } from '@tauri-apps/plugin-os'
import { isTauri } from './ipc'

let mobileCache: boolean | null = null

/** iOS or Android. Outside Tauri (plain `vite` in a browser) the user agent decides. */
export function isMobile(): boolean {
  if (mobileCache !== null) return mobileCache
  let mobile = /Android|iPhone|iPad|iPod/i.test(navigator.userAgent)
  if (isTauri()) {
    try {
      const p = platform()
      mobile = p === 'ios' || p === 'android'
    } catch {
      /* keep the user-agent guess */
    }
  }
  mobileCache = mobile
  return mobile
}

export const isDesktop = () => !isMobile()

export type Platform = ReturnType<typeof platform>

/** Android only. Outside Tauri the user agent decides. */
export function isAndroid(): boolean {
  const os = currentPlatform()
  return os ? os === 'android' : /Android/i.test(navigator.userAgent)
}

/** The OS reported by Tauri; null outside Tauri (plain `vite` in a browser). */
export function currentPlatform(): Platform | null {
  if (!isTauri()) return null
  try {
    return platform()
  } catch {
    return null
  }
}
