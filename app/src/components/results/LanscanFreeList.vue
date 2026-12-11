<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, Copy } from 'lucide-vue-next'
import EmptyState from '../EmptyState.vue'
import { Button } from '@/components/ui/button'
import { copyText } from '@/lib/files'
import { errorMessage } from '@/lib/format'
import { rangeLabel, toRanges } from '@/lib/net'
import { useUiStore } from '@/stores/ui'

/** `free` is null until a sweep has probed every address. */
const props = defineProps<{
  free: string[] | null
  running?: boolean
  nobodyAnswered: boolean
  /** ports a device on the path answers for every address */
  interceptedPorts?: number[]
}>()
const { t } = useI18n()
const ui = useUiStore()
const ranges = computed(() => toRanges(props.free ?? []))

async function copy(text: string) {
  try {
    await copyText(text)
    ui.toast(t('common.copied'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}
</script>

<template>
  <p v-if="!free" class="px-4 py-8 text-center text-sm text-on-surface-variant">
    {{
      running
        ? t('lanscan.freeWait')
        : interceptedPorts?.length
          ? t('lanscan.freeIntercepted', { ports: interceptedPorts.join(', ') })
          : t('lanscan.freeIncomplete')
    }}
  </p>
  <EmptyState v-else-if="!free.length" :title="t('lanscan.freeNone')" />
  <template v-else>
    <p v-if="nobodyAnswered" role="alert" class="border-b border-outline-variant px-4 py-3 text-sm text-error">
      {{ t('lanscan.freeNobody') }}
    </p>
    <div class="flex justify-end border-b border-outline-variant px-4 py-2">
      <Button variant="secondary" size="sm" @click="copy(free.join('\n'))">
        <Copy />
        {{ t('lanscan.copyAll') }}
      </Button>
    </div>
    <ul class="max-h-[60vh] overflow-auto">
      <li v-for="r in ranges" :key="r.start" class="border-b border-outline-variant last:border-b-0">
        <button
          v-if="r.ips.length === 1"
          type="button"
          class="flex min-h-11 w-full items-center gap-2 px-4 py-2 text-left hover:bg-state-hover"
          :aria-label="t('lanscan.copyIp', { ip: r.start })"
          @click="copy(r.start)"
        >
          <Copy class="size-4 shrink-0 text-on-surface-variant" />
          <span class="font-mono text-sm font-medium tabular">{{ r.start }}</span>
        </button>
        <details v-else class="group">
          <summary
            class="flex min-h-11 cursor-pointer list-none flex-wrap items-center gap-x-2 px-4 py-2 hover:bg-state-hover [&::-webkit-details-marker]:hidden"
          >
            <ChevronDown class="size-4 shrink-0 -rotate-90 text-on-surface-variant transition-transform group-open:rotate-0" />
            <span class="font-mono text-sm font-medium tabular">{{ rangeLabel(r) }}</span>
            <span class="ml-auto text-xs text-on-surface-variant">{{ t('lanscan.freeInRange', { count: r.ips.length }) }}</span>
          </summary>
          <div class="flex flex-wrap gap-1.5 px-4 pt-1 pb-3">
            <button
              v-for="ip in r.ips"
              :key="ip"
              type="button"
              class="inline-flex min-h-11 items-center rounded-full bg-secondary px-3 font-mono text-xs tabular hover:bg-secondary-hover medium:min-h-9"
              :aria-label="t('lanscan.copyIp', { ip })"
              @click="copy(ip)"
            >
              {{ ip }}
            </button>
          </div>
        </details>
      </li>
    </ul>
    <p class="border-t border-outline-variant px-4 py-3 text-xs text-on-surface-variant">{{ t('lanscan.freeNote') }}</p>
  </template>
</template>
