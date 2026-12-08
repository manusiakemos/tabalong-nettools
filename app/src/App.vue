<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { WifiOff } from 'lucide-vue-next'
import AppSidebar from '@/components/AppSidebar.vue'
import TopBar from '@/components/TopBar.vue'
import TermsDialog from '@/components/TermsDialog.vue'
import ConfirmDialog from '@/components/ConfirmDialog.vue'
import Toaster from '@/components/Toaster.vue'
import { useNetStore } from '@/stores/net'

const { t } = useI18n()
const net = useNetStore()

/** Tool screens stay alive so running tasks and results survive navigation. */
const keepAlive = [
  'HomeView',
  'PingView',
  'TracerouteView',
  'DnsView',
  'PortscanView',
  'WhoisView',
  'TelnetView',
  'LanscanView',
  'ServersView',
  'TasksView',
]
</script>

<template>
  <div class="flex h-full">
    <aside class="hidden w-60 shrink-0 border-r bg-sidebar pt-safe pl-safe md:block lg:w-64">
      <AppSidebar />
    </aside>
    <div class="flex min-w-0 flex-1 flex-col">
      <TopBar />
      <div
        v-if="!net.online"
        role="status"
        class="flex items-center gap-2 border-b bg-warning/10 px-4 py-2 pr-safe pl-safe text-xs md:px-6"
      >
        <WifiOff class="size-4 shrink-0 text-warning" />
        <span><strong class="font-medium">{{ t('offline.title') }}.</strong> {{ t('offline.body') }}</span>
      </div>
      <main class="min-h-0 flex-1 overflow-y-auto pr-safe pb-safe pl-safe md:pl-0">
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
  </div>
</template>
