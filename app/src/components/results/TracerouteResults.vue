<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import StatGrid from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import IpFlag from '../IpFlag.vue'
import { tbl } from './table'
import type { TracerouteItem, TracerouteSummary } from '@/lib/ipc'
import { fmtMs } from '@/lib/format'

const props = defineProps<{ items: TracerouteItem[]; summary: TracerouteSummary | null }>()
const { t } = useI18n()

const hops = computed(() => [...props.items].sort((a, b) => a.ttl - b.ttl))
const stats = computed(() =>
  props.summary
    ? [
        { label: t('traceroute.destination'), value: props.summary.ip, ip: props.summary.ip },
        { label: t('traceroute.hops'), value: String(props.summary.hops) },
        {
          label: t('traceroute.reached'),
          value: props.summary.reached ? t('common.yes') : t('common.no'),
          tone: (props.summary.reached ? 'good' : 'warn') as 'good' | 'warn',
        },
      ]
    : [],
)
const silent = (h: TracerouteItem) => !h.ip && h.rttsMs.every((r) => r === null)
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
  <ResultPanel v-if="items.length" :title="t('tools.traceroute.name')" :count="items.length">
    <div class="overflow-x-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th" class="w-12">{{ t('traceroute.hop') }}</th>
            <th :class="tbl.th">{{ t('traceroute.address') }}</th>
            <th :class="tbl.th" class="text-right">{{ t('traceroute.rtts') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="h in hops" :key="h.ttl" :class="[tbl.row, h.reached ? 'bg-surface-container' : '']">
            <td :class="tbl.td" class="text-on-surface-variant">{{ h.ttl }}</td>
            <td :class="tbl.td">
              <template v-if="silent(h)">
                <span class="text-on-surface-variant">*</span>
                <span class="ml-2 font-sans text-xs text-on-surface-variant">{{ t('traceroute.noReply') }}</span>
              </template>
              <template v-else>
                <div class="break-all">
                  {{ h.hostname || h.ip || '*' }}<IpFlag v-if="!h.hostname || h.hostname === h.ip" :ip="h.ip" />
                </div>
                <div v-if="h.hostname && h.ip && h.hostname !== h.ip" class="text-xs break-all text-on-surface-variant">
                  {{ h.ip }}<IpFlag :ip="h.ip" />
                </div>
              </template>
            </td>
            <td :class="tbl.td" class="text-right whitespace-nowrap">
              <span v-for="(r, idx) in h.rttsMs" :key="idx" class="ml-3 first:ml-0" :class="r === null ? 'text-on-surface-variant' : ''">
                {{ r === null ? '*' : fmtMs(r) }}
              </span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </ResultPanel>
</template>
