<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ShieldAlert, ShieldQuestionMark } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { HostKeyPrompt } from '@/lib/ipc'

/**
 * Host key confirmation for SSH (`hostKey` event).
 * - new: algorithm + SHA256 fingerprint, Reject / Accept once / Accept and remember.
 * - changed: strong MITM warning with old vs new fingerprint; Reject has the
 *   initial focus and both accept buttons stay disabled until the user ticks
 *   an explicit confirmation.
 * Closing the dialog any other way counts as Reject.
 */
const props = defineProps<{ prompt: HostKeyPrompt | null }>()
/** `fingerprint`: the key this answer is about (the one on screen when it was given) */
const emit = defineEmits<{ reply: [accept: boolean, remember: boolean, fingerprint: string] }>()
const { t } = useI18n()

/** Accepting is enabled shortly after a key appears, so a click aimed at the previous question cannot accept a new one. */
const ARM_MS = 600

const confirmed = ref(false)
const armed = ref(false)
let armTimer: ReturnType<typeof setTimeout> | undefined
const rejectBtn = ref<InstanceType<typeof Button> | null>(null)
const changed = computed(() => props.prompt?.status === 'changed')
const canAccept = computed(() => armed.value && (!changed.value || confirmed.value))

function reply(accept: boolean, remember: boolean) {
  if (props.prompt) emit('reply', accept, remember, props.prompt.fingerprint)
}

const open = computed({
  get: () => !!props.prompt,
  set: (v) => {
    if (!v) reply(false, false)
  },
})

watch(
  () => props.prompt,
  (p) => {
    confirmed.value = false
    armed.value = false
    clearTimeout(armTimer)
    if (p) armTimer = setTimeout(() => (armed.value = true), ARM_MS)
    if (p?.status === 'changed') void nextTick(() => (rejectBtn.value?.$el as HTMLElement | undefined)?.focus())
  },
  { immediate: true },
)
onBeforeUnmount(() => clearTimeout(armTimer))

/** Keep focus on Reject for a changed key instead of the first focusable element. */
function onOpenAutoFocus(e: Event) {
  if (!changed.value) return
  e.preventDefault()
  ;(rejectBtn.value?.$el as HTMLElement | undefined)?.focus()
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-w-lg" :show-close="false" :dismissable="false" @open-auto-focus="onOpenAutoFocus">
      <template v-if="prompt">
        <DialogHeader class="pr-0">
          <span
            class="mb-1 inline-flex size-11 items-center justify-center rounded-full ring-1"
            :class="changed ? 'bg-accent-red/10 text-error ring-accent-red/30' : 'bg-surface-container text-on-surface ring-outline-variant'"
          >
            <component :is="changed ? ShieldAlert : ShieldQuestionMark" class="size-5" :stroke-width="1.7" />
          </span>
          <DialogTitle>{{ changed ? t('ssh.hostKeyChangedTitle') : t('ssh.hostKeyNewTitle') }}</DialogTitle>
          <DialogDescription class="leading-relaxed" :class="changed ? 'text-on-surface' : ''">
            {{
              changed
                ? t('ssh.hostKeyChangedBody', { host: prompt.host, port: prompt.port })
                : t('ssh.hostKeyNewBody', { host: prompt.host, port: prompt.port })
            }}
          </DialogDescription>
        </DialogHeader>

        <dl class="flex flex-col gap-3 rounded-md bg-surface-container px-5 py-4 text-sm">
          <div>
            <dt class="text-xs text-on-surface-variant">{{ t('ssh.algorithm') }}</dt>
            <dd class="font-mono">{{ prompt.algorithm }}</dd>
          </div>
          <div v-if="changed && prompt.knownFingerprint">
            <dt class="text-xs text-on-surface-variant">{{ t('ssh.oldFingerprint') }}</dt>
            <dd class="font-mono text-xs break-all select-text">{{ prompt.knownFingerprint }}</dd>
          </div>
          <div>
            <dt class="flex items-center gap-2 text-xs text-on-surface-variant">
              <span v-if="changed" class="size-2 rounded-full bg-accent-red" aria-hidden="true" />
              {{ changed ? t('ssh.newFingerprint') : t('ssh.fingerprint') }}
            </dt>
            <dd class="font-mono text-xs break-all select-text">{{ prompt.fingerprint }}</dd>
          </div>
        </dl>

        <div v-if="changed" class="flex items-start gap-3">
          <Checkbox id="hk-confirm" v-model="confirmed" class="mt-0.5" />
          <Label for="hk-confirm" class="leading-snug font-normal">{{ t('ssh.confirmChange') }}</Label>
        </div>

        <DialogFooter class="gap-2">
          <Button ref="rejectBtn" :variant="changed ? 'default' : 'outline'" @click="reply(false, false)">
            {{ t('ssh.reject') }}
          </Button>
          <Button variant="outline" :disabled="!canAccept" @click="reply(true, false)">
            {{ t('ssh.acceptOnce') }}
          </Button>
          <Button :variant="changed ? 'outline' : 'default'" :disabled="!canAccept" @click="reply(true, true)">
            {{ t('ssh.acceptRemember') }}
          </Button>
        </DialogFooter>
      </template>
    </DialogContent>
  </Dialog>
</template>
