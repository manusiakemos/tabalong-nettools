<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { useMediaQuery } from '@vueuse/core'
import { ChevronRight, Pencil, Trash2 } from 'lucide-vue-next'
import { Sheet, SheetContent, DialogTitle, DialogDescription } from '@/components/ui/sheet'
import { Separator } from '@/components/ui/separator'
import type { Server } from '@/lib/ipc'
import { TOOLS } from '@/lib/tools'

const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ server: Server | null }>()
const emit = defineEmits<{ edit: [server: Server]; delete: [server: Server] }>()
const { t } = useI18n()
const router = useRouter()
const wide = useMediaQuery('(min-width: 768px)')

const tools = computed(() => TOOLS.filter((x) => x.kind !== 'lanscan'))

function go(route: string, usesPort?: boolean) {
  if (!props.server) return
  const query: Record<string, string> = { host: props.server.host }
  if (usesPort && props.server.port) query.port = String(props.server.port)
  open.value = false
  void router.push({ name: route, query })
}
</script>

<template>
  <Sheet v-model:open="open">
    <SheetContent :side="wide ? 'right' : 'bottom'">
      <div v-if="server" class="flex flex-col gap-1">
        <DialogTitle class="text-base font-semibold">{{ server.name }}</DialogTitle>
        <DialogDescription class="font-mono text-sm break-all text-muted-foreground">
          {{ server.host }}<template v-if="server.port">:{{ server.port }}</template>
        </DialogDescription>
      </div>
      <p class="mt-2 text-xs font-semibold tracking-wide text-muted-foreground uppercase">{{ t('servers.runTool') }}</p>
      <nav class="-mx-2 flex flex-col">
        <button
          v-for="tool in tools"
          :key="tool.kind"
          type="button"
          class="tap flex items-center gap-3 rounded-md px-2 text-left text-sm hover:bg-muted"
          @click="go(tool.route, tool.usesPort)"
        >
          <component :is="tool.icon" class="size-4 text-primary" />
          <span class="flex-1">{{ t(`tools.${tool.kind}.name`) }}</span>
          <ChevronRight class="size-4 text-muted-foreground" />
        </button>
      </nav>
      <Separator />
      <div v-if="server" class="-mx-2 flex flex-col">
        <button
          type="button"
          class="tap flex items-center gap-3 rounded-md px-2 text-left text-sm hover:bg-muted"
          @click="(open = false), emit('edit', server)"
        >
          <Pencil class="size-4 text-muted-foreground" />
          {{ t('common.edit') }}
        </button>
        <button
          type="button"
          class="tap flex items-center gap-3 rounded-md px-2 text-left text-sm text-destructive hover:bg-destructive/5"
          @click="(open = false), emit('delete', server)"
        >
          <Trash2 class="size-4" />
          {{ t('common.delete') }}
        </button>
      </div>
    </SheetContent>
  </Sheet>
</template>
