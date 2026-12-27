<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { Pencil, Trash2 } from 'lucide-vue-next'
import { Sheet, SheetContent, DialogTitle, DialogDescription } from '@/components/ui/sheet'
import ListItem from './ListItem.vue'
import type { Server } from '@/lib/ipc'
import { TOOLS, type ToolKind } from '@/lib/tools'
import { useWindowClass } from '@/composables/useWindowClass'

const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ server: Server | null }>()
const emit = defineEmits<{ edit: [server: Server]; delete: [server: Server] }>()
const { t } = useI18n()
const router = useRouter()
const { compact } = useWindowClass()

// LAN Scan and the subnet calculator take a subnet, Speed Test a server profile,
// and Wi-Fi Analyzer no target at all, so a saved host cannot prefill them.
const NO_HOST: ToolKind[] = ['lanscan', 'subnet', 'speedtest', 'wifi']
const tools = TOOLS.filter((x) => !NO_HOST.includes(x.kind))

function go(route: string, usesPort?: boolean) {
  const s = props.server
  if (!s) return
  const query: Record<string, string> = { host: s.host }
  if (route === 'ssh') {
    // A server's port usually belongs to its main service (web, mail...);
    // only use it for SSH when the entry is set up for SSH.
    const sshEntry = !!(s.sshUser || s.sshCredentialId)
    if (sshEntry && s.port) query.port = String(s.port)
    if (s.sshUser) query.user = s.sshUser
    if (s.sshCredentialId) query.credentialId = s.sshCredentialId
  } else if (usesPort && s.port) query.port = String(s.port)
  open.value = false
  void router.push({ name: route, query })
}
</script>

<template>
  <!-- MD3: modal bottom sheet on compact, side sheet on medium+. -->
  <Sheet v-model:open="open">
    <SheetContent :side="compact ? 'bottom' : 'right'">
      <div v-if="server" class="flex flex-col gap-1 px-2">
        <DialogTitle class="text-lg">{{ server.name }}</DialogTitle>
        <DialogDescription class="font-mono break-all">
          {{ server.host }}<template v-if="server.port">:{{ server.port }}</template>
        </DialogDescription>
      </div>
      <p class="section-label px-2 pt-2">{{ t('servers.runTool') }}</p>
      <ul class="-mx-2 overflow-hidden rounded-lg">
        <li v-for="tool in tools" :key="tool.kind">
          <ListItem
            as="button"
            :icon="tool.icon"
            :headline="t(`tools.${tool.kind}.name`)"
            chevron
            :dense="!compact"
            @click="go(tool.route, tool.usesPort)"
          />
        </li>
      </ul>
      <div v-if="server" class="-mx-2 border-t border-outline-variant pt-2">
        <ListItem
          as="button"
          :icon="Pencil"
          tone="muted"
          :headline="t('common.edit')"
          :dense="!compact"
          @click="(open = false), emit('edit', server)"
        />
        <ListItem
          as="button"
          :icon="Trash2"
          tone="muted"
          :headline="t('common.delete')"
          :dense="!compact"
          @click="(open = false), emit('delete', server)"
        />
      </div>
    </SheetContent>
  </Sheet>
</template>
