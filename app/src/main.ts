import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './router'
import { i18n } from './i18n'
import { useSettingsStore } from './stores/settings'
import { useUiStore } from './stores/ui'
import './style.css'

const app = createApp(App)
app.use(createPinia())
app.use(i18n)
app.use(router)

// A screen that fails to load (e.g. the dev server stopped, or a stale chunk
// after an update) must not fail silently: tell the user and offer a reload.
router.onError((err) => {
  const message = err instanceof Error ? err.message : String(err)
  console.error('navigation failed', err)
  useUiStore().toast(`${i18n.global.t('app.screenLoadFailed')} (${message})`, 'error', 6000)
})

// Load settings (theme, locale) before first paint of content.
void useSettingsStore()
  .load()
  .finally(() => app.mount('#app'))
