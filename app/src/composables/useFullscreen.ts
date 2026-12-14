import { onActivated, onBeforeUnmount, onDeactivated, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isTauri } from '@/lib/ipc'
import { isDesktop } from '@/lib/platform'

/**
 * Focus mode for a session screen: the screen covers the whole app window
 * (the caller applies the layout), and on desktop the native window goes
 * fullscreen too. A window that was already fullscreen is left that way.
 *
 * Shortcut: F11 (Windows, Linux) or Ctrl+Cmd+F (macOS). The listener runs in
 * the capture phase so the key never reaches the terminal.
 */
export function useFullscreen() {
  const active = ref(false)
  /** the screen is shown (KeepAlive keeps hidden screens alive) */
  let shown = true
  const native = isTauri() && isDesktop()
  /** we turned the native window fullscreen and must undo it */
  let ownsNative = false
  let enteredAt = 0
  let unlistenResize: (() => void) | null = null

  async function setNative(on: boolean) {
    if (!native) return
    const win = getCurrentWindow()
    try {
      if (on) {
        if (await win.isFullscreen()) return
        await win.setFullscreen(true)
        ownsNative = true
        enteredAt = Date.now()
        unlistenResize ??= await win.onResized(onWindowResized)
      } else if (ownsNative) {
        ownsNative = false
        await win.setFullscreen(false)
      }
    } catch (e) {
      console.warn('window fullscreen failed', e)
    }
  }

  /** The user left native fullscreen from the OS (green button, menu): leave focus mode too. */
  async function onWindowResized() {
    if (!ownsNative || Date.now() - enteredAt < 1500) return
    try {
      if (!(await getCurrentWindow().isFullscreen())) {
        ownsNative = false
        active.value = false
      }
    } catch {
      /* ignore */
    }
  }

  function enter() {
    if (active.value) return
    active.value = true
    void setNative(true)
  }

  function exit() {
    if (!active.value) return
    active.value = false
    void setNative(false)
  }

  function toggle() {
    if (active.value) exit()
    else enter()
  }

  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent)

  /** Only listens while `enabled()` is true (e.g. a session is open). */
  function bindShortcut(enabled: () => boolean) {
    const onKey = (e: KeyboardEvent) => {
      if (!shown || !enabled()) return
      const hit = isMac ? e.key.toLowerCase() === 'f' && e.metaKey && e.ctrlKey : e.key === 'F11'
      if (!hit) return
      e.preventDefault()
      e.stopPropagation()
      toggle()
    }
    window.addEventListener('keydown', onKey, true)
    onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
  }

  onActivated(() => (shown = true))
  onDeactivated(() => {
    shown = false
    exit()
  })
  onBeforeUnmount(() => {
    exit()
    unlistenResize?.()
    unlistenResize = null
  })

  return { active, enter, exit, toggle, bindShortcut, shortcut: isMac ? '⌃⌘F' : 'F11' }
}
