<script setup lang="ts" generic="V extends string">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'
import type { SegmentOption } from '.'

/**
 * MD3 segmented button (single select) drawn as the Antigravity `.tabs`
 * control: pill track on --secondary, selected segment on --surface with
 * --shadow-sm. Behaves as a radio group.
 */
const props = defineProps<{
  options: SegmentOption<V>[]
  label: string
  disabled?: boolean
  class?: HTMLAttributes['class']
}>()
const model = defineModel<V>({ required: true })

function onKey(e: KeyboardEvent, i: number) {
  const dir = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
  if (!dir) return
  e.preventDefault()
  const next = props.options[(i + dir + props.options.length) % props.options.length]
  model.value = next.value
  const group = (e.currentTarget as HTMLElement).parentElement
  ;(group?.querySelectorAll<HTMLButtonElement>('[role=radio]')[props.options.indexOf(next)])?.focus()
}
</script>

<template>
  <div
    role="radiogroup"
    :aria-label="label"
    :aria-disabled="disabled || undefined"
    :class="
      cn(
        'inline-grid auto-cols-fr grid-flow-col gap-1 rounded-full border border-outline-variant bg-secondary p-1',
        disabled && 'opacity-50',
        props.class,
      )
    "
  >
    <button
      v-for="(o, i) in options"
      :key="o.value"
      type="button"
      role="radio"
      :aria-checked="model === o.value"
      :tabindex="model === o.value ? 0 : -1"
      :disabled="disabled"
      class="inline-flex min-h-9 min-w-0 items-center justify-center gap-1.5 rounded-full px-3 text-sm whitespace-nowrap transition-[background-color,color,box-shadow] duration-300 ease-out-quint"
      :class="
        model === o.value
          ? 'bg-surface text-on-surface shadow-sm'
          : 'text-on-surface-variant hover:bg-state-hover hover:text-on-surface'
      "
      @click="model = o.value"
      @keydown="onKey($event, i)"
    >
      <component :is="o.icon" v-if="o.icon" class="size-4 shrink-0" />
      <span class="truncate">{{ o.label }}</span>
    </button>
  </div>
</template>
