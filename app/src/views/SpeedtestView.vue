<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleGauge, Pencil, Plus, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Chip } from '@/components/ui/chip'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import EmptyState from '@/components/EmptyState.vue'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import SpeedtestResults from '@/components/results/SpeedtestResults.vue'
import SpeedtestServerDialog from '@/components/speedtest/SpeedtestServerDialog.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { SPEEDTEST_MAX_CAP_MB, SPEEDTEST_MAX_DURATION_SEC, SPEEDTEST_MAX_STREAMS, type SpeedtestServer } from '@/lib/ipc'
import { errorMessage, fmtDuration } from '@/lib/format'
import { intOr } from '@/lib/num'
import { findProfile, librespeedBase, serverAddress, serverHost, serverName } from '@/lib/speedtest'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const task = useTask('speedtest')
const settings = useSettingsStore()
const ui = useUiStore()

/** Picker value of the unsaved profile rebuilt from Recent Tasks. */
const HISTORY = '__history__'

const history = ref<SpeedtestServer | null>(null)
const historyPicked = ref(false)
const parts = reactive({ ping: true, download: true, upload: true })
const opts = reactive({ streams: 4, durationSec: 10, maxMb: 0 })

const servers = computed(() => settings.values.speedtestServers)
const current = computed<SpeedtestServer | null>(() => {
  if (historyPicked.value && history.value) return history.value
  return servers.value.find((s) => s.id === settings.values.speedtestActive) ?? servers.value[0] ?? null
})

function select(id: string) {
  historyPicked.value = id === HISTORY
  if (!historyPicked.value) settings.set('speedtestActive', id).catch((e) => ui.toast(errorMessage(e), 'error'))
}

const selected = computed({
  get: () => (historyPicked.value && history.value ? HISTORY : (current.value?.id ?? '')),
  set: select,
})

const protocolName = computed(() => {
  const s = current.value
  if (!s) return ''
  if (s.protocol === 'iperf3') return 'iperf3'
  return librespeedBase(s) !== null ? 'LibreSpeed' : 'HTTP'
})

const uploadAvailable = computed(() => !(current.value?.protocol === 'http' && !current.value.uploadUrl))
const uploadOn = computed(() => parts.upload && uploadAvailable.value)
const anyPart = computed(() => parts.ping || parts.download || uploadOn.value)
const canStart = computed(() => !!current.value && anyPart.value)

const duration = computed(() => intOr(opts.durationSec, 10, 1, SPEEDTEST_MAX_DURATION_SEC))
const capMb = computed(() => intOr(opts.maxMb, 0, 0, SPEEDTEST_MAX_CAP_MB))

function start() {
  const s = current.value
  if (!s || !canStart.value) return
  void task.start(serverName(s), {
    protocol: s.protocol,
    server: serverName(s),
    downloadUrl: s.downloadUrl,
    uploadUrl: s.uploadUrl,
    pingUrl: s.pingUrl,
    insecure: s.insecure,
    host: s.host,
    port: s.port,
    ping: parts.ping,
    download: parts.download,
    upload: uploadOn.value,
    streams: intOr(opts.streams, 4, 1, SPEEDTEST_MAX_STREAMS),
    durationSec: duration.value,
    maxMb: capMb.value,
  })
}

const progressText = (done: number, total: number) => t('task.progress', { done: fmtDuration(done), total: fmtDuration(total) })

const dialogOpen = ref(false)
const dialogServer = ref<SpeedtestServer | null>(null)

function add() {
  dialogServer.value = null
  dialogOpen.value = true
}

function edit() {
  if (!current.value) return
  dialogServer.value = current.value
  dialogOpen.value = true
}

/** The store already selected the saved profile. */
function onSaved() {
  historyPicked.value = false
  history.value = null
}

async function remove() {
  const s = current.value
  if (!s?.id) return
  const ok = await ui.confirm({
    title: t('speedtest.deleteTitle'),
    description: t('speedtest.deleteBody', { name: serverName(s) }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await settings.removeSpeedtestServer(s.id)
    ui.toast(t('speedtest.deleted'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

useToolQuery('speedtest', {
  onPrefill(h) {
    if (!h) return
    const host = h.replace(/^\[|\]$/g, '').toLowerCase()
    const match = servers.value.find((s) => serverHost(s).toLowerCase() === host)
    if (match) select(match.id)
  },
  onRerun(params) {
    // The stored params are complete, so a deleted profile can still be run.
    const saved = findProfile(servers.value, params)
    if (saved) select(saved.id)
    else {
      history.value = {
        id: '',
        label: params.server,
        protocol: params.protocol,
        downloadUrl: params.downloadUrl,
        uploadUrl: params.uploadUrl,
        pingUrl: params.pingUrl,
        insecure: params.insecure,
        host: params.host,
        port: params.port,
      }
      historyPicked.value = true
    }
    Object.assign(parts, { ping: params.ping, download: params.download, upload: params.upload })
    Object.assign(opts, { streams: params.streams, durationSec: params.durationSec, maxMb: params.maxMb })
    start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :format-progress="progressText" @start="start">
    <template #target>
      <Field :label="t('speedtest.server')" for="st-server" class="flex-1">
        <NativeSelect id="st-server" v-model="selected" :disabled="task.running || !current">
          <option v-if="!current" value="">{{ t('speedtest.noServer') }}</option>
          <option v-for="s in servers" :key="s.id" :value="s.id">{{ serverName(s) }}</option>
          <option v-if="history" :value="HISTORY">{{ t('speedtest.history', { name: serverName(history) }) }}</option>
        </NativeSelect>
      </Field>
      <div class="flex gap-2">
        <Button
          type="button"
          variant="outline"
          size="icon"
          :aria-label="t('speedtest.addServer')"
          :title="t('speedtest.addServer')"
          :disabled="task.running"
          @click="add"
        >
          <Plus aria-hidden="true" />
        </Button>
        <Button
          type="button"
          variant="outline"
          size="icon"
          :aria-label="t('speedtest.editServer')"
          :title="t('speedtest.editServer')"
          :disabled="task.running || !current"
          @click="edit"
        >
          <Pencil aria-hidden="true" />
        </Button>
        <Button
          type="button"
          variant="outline"
          size="icon"
          :aria-label="t('speedtest.deleteServer')"
          :title="t('speedtest.deleteServer')"
          :disabled="task.running || !current?.id"
          @click="remove"
        >
          <Trash2 aria-hidden="true" />
        </Button>
      </div>
    </template>
    <template v-if="current" #options>
      <div class="flex flex-col gap-3">
        <div class="flex flex-col gap-3 medium:flex-row medium:items-center medium:justify-between">
          <div class="flex flex-wrap gap-x-2 gap-y-3" role="group" :aria-label="t('speedtest.parts')">
            <Chip :selected="parts.ping" :disabled="task.running" @toggle="parts.ping = !parts.ping">
              {{ t('speedtest.ping') }}
            </Chip>
            <Chip :selected="parts.download" :disabled="task.running" @toggle="parts.download = !parts.download">
              {{ t('speedtest.download') }}
            </Chip>
            <Chip :selected="uploadOn" :disabled="task.running || !uploadAvailable" @toggle="parts.upload = !parts.upload">
              {{ t('speedtest.upload') }}
            </Chip>
          </div>
          <p class="min-w-0 px-1 font-mono text-xs break-all text-on-surface-variant">{{ protocolName }} · {{ serverAddress(current) }}</p>
        </div>
        <p v-if="!anyPart" class="px-1 text-xs text-error">{{ t('speedtest.pickPart') }}</p>
        <p v-if="!uploadAvailable" class="px-1 text-xs text-on-surface-variant">{{ t('speedtest.noUpload') }}</p>
      </div>
    </template>
    <template #advanced>
      <Field :label="t('speedtest.streams')" for="st-streams" :hint="t('speedtest.max', { n: SPEEDTEST_MAX_STREAMS })">
        <Input
          id="st-streams"
          v-model.number="opts.streams"
          type="number"
          min="1"
          :max="SPEEDTEST_MAX_STREAMS"
          inputmode="numeric"
          class="font-mono"
        />
      </Field>
      <Field :label="t('speedtest.duration')" for="st-duration" :hint="t('speedtest.max', { n: SPEEDTEST_MAX_DURATION_SEC })">
        <Input
          id="st-duration"
          v-model.number="opts.durationSec"
          type="number"
          min="1"
          :max="SPEEDTEST_MAX_DURATION_SEC"
          inputmode="numeric"
          class="font-mono"
        />
      </Field>
      <Field :label="t('speedtest.maxMb')" for="st-cap" :hint="t('speedtest.maxMbHint')">
        <Input
          id="st-cap"
          v-model.number="opts.maxMb"
          type="number"
          min="0"
          :max="SPEEDTEST_MAX_CAP_MB"
          step="50"
          inputmode="numeric"
          class="font-mono"
        />
      </Field>
    </template>
    <template #notice>
      <p
        v-if="current && (parts.download || uploadOn)"
        class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant"
      >
        {{
          capMb
            ? t('speedtest.noticeCapped', { mb: capMb })
            : t('speedtest.notice', { s: duration, mb: Math.round(duration * 12.5) })
        }}
      </p>
    </template>

    <section v-if="!current && !task.running && !task.status" class="rounded-lg bg-surface-container">
      <EmptyState :icon="CircleGauge" :title="t('speedtest.emptyTitle')" :hint="t('speedtest.emptyHint')">
        <dl class="mt-3 grid w-full max-w-2xl gap-3 text-left medium:grid-cols-2">
          <div class="min-w-0 rounded-md bg-surface px-5 py-4">
            <dt class="text-sm font-medium">LibreSpeed</dt>
            <dd class="mt-1 flex flex-col gap-2 text-sm text-on-surface-variant">
              <span>{{ t('speedtest.librespeedRun') }}</span>
              <code class="font-mono text-xs break-words text-on-surface select-text">
                docker run -d -p 8080:8080 ghcr.io/librespeed/speedtest
              </code>
              <span>{{ t('speedtest.librespeedThen') }}</span>
              <code class="font-mono text-xs break-all text-on-surface select-text">http://&lt;server&gt;:8080/</code>
            </dd>
          </div>
          <div class="min-w-0 rounded-md bg-surface px-5 py-4">
            <dt class="text-sm font-medium">iperf3</dt>
            <dd class="mt-1 flex flex-col gap-2 text-sm text-on-surface-variant">
              <span>{{ t('speedtest.iperfRun') }}</span>
              <code class="font-mono text-xs text-on-surface select-text">iperf3 -s</code>
              <span>{{ t('speedtest.iperfThen') }}</span>
              <code class="font-mono text-xs text-on-surface select-text">5201</code>
            </dd>
          </div>
        </dl>
        <Button type="button" class="mt-3" @click="add">
          <Plus aria-hidden="true" />
          {{ t('speedtest.addServer') }}
        </Button>
      </EmptyState>
    </section>

    <SpeedtestResults :items="task.items" :summary="task.summary" :running="task.running" />
    <SpeedtestServerDialog v-model:open="dialogOpen" :server="dialogServer" @saved="onSaved" />
  </ToolPage>
</template>
