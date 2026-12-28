<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { WifiOff } from 'lucide-vue-next'
import AppNav from '@/components/AppNav.vue'
import TopBar from '@/components/TopBar.vue'
import TermsDialog from '@/components/TermsDialog.vue'
import ConfirmDialog from '@/components/ConfirmDialog.vue'
import Toaster from '@/components/Toaster.vue'
import UpdateDialog from '@/components/UpdateDialog.vue'
import { useNetStore } from '@/stores/net'
import { useWindowClass } from '@/composables/useWindowClass'

const { t } = useI18n()
const net = useNetStore()
const { medium, expanded } = useWindowClass()

/** Tool screens stay alive so running tasks and results survive navigation. */
const keepAlive = [
  'HomeView',
  'PingView',
  'TracerouteView',
  'DnsView',
  'PortscanView',
  'WhoisView',
  'IpinfoView',
  'TelnetView',
  'SshView',
  'LanscanView',
  'SubnetView',
  'WifiView',
  'HttpbenchView',
  'SpeedtestView',
  'ServersView',
  'TasksView',
  'AiView',
]
</script>

<template>
  <!--
    Edge to edge: the shell is pinned to the full viewport (fixed inset-0) so
    the surface colour runs under the status bar and the home indicator; only
    the content column scrolls, padded by the safe-area insets.
  -->
  <div class="fixed inset-0 flex bg-surface text-on-surface">
    <aside v-if="medium" class="shrink-0 bg-surface-container pl-safe">
      <AppNav variant="rail" />
    </aside>
    <aside v-else-if="expanded" class="shrink-0 bg-surface-container pl-safe">
      <AppNav variant="drawer" />
    </aside>

    <div class="flex min-w-0 flex-1 flex-col">
      <TopBar />
      <div
        v-if="!net.online"
        role="status"
        class="flex items-center gap-3 border-b border-outline-variant bg-surface-container px-4 py-2.5 pr-safe pl-safe text-sm medium:px-6"
      >
        <span class="size-2 shrink-0 rounded-full bg-accent-yellow" aria-hidden="true" />
        <WifiOff class="size-[18px] shrink-0 text-on-surface-variant" />
        <span><span class="font-medium">{{ t('offline.title') }}.</span> {{ t('offline.body') }}</span>
      </div>
      <main class="min-h-0 flex-1 overflow-y-auto overscroll-contain pr-safe pb-safe" :class="medium || expanded ? '' : 'pl-safe'">
        <RouterView v-slot="{ Component }">
          <KeepAlive :include="keepAlive">
            <component :is="Component" />
          </KeepAlive>
        </RouterView>
      </main>
    </div>
    <TermsDialog />
    <ConfirmDialog />
    <Toaster />
    <UpdateDialog />
  </div>
</template>
