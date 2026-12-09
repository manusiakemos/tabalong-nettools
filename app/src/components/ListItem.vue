<script setup lang="ts">
import { computed, type Component } from 'vue'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import { ChevronRight } from 'lucide-vue-next'
import { cn } from '@/lib/utils'

/**
 * MD3 list item: one line = 56px, two lines = 72px (dense: 48 / 64px on wide
 * screens), leading icon in an Antigravity `.icon-chip` style circle, optional
 * supporting text and trailing slot. Hover/press/focus via state layer.
 */
const props = withDefaults(
  defineProps<{
    as?: 'div' | 'button' | 'a'
    to?: RouteLocationRaw
    icon?: Component
    headline?: string
    supporting?: string
    /** mono supporting text (hosts, IPs) */
    monoSupporting?: boolean
    chevron?: boolean
    dense?: boolean
    tone?: 'default' | 'muted'
    class?: string
  }>(),
  { as: 'div', tone: 'default' },
)

const tag = computed(() => (props.to ? RouterLink : props.as))
const twoLine = computed(() => !!props.supporting)
</script>

<template>
  <component
    :is="tag"
    :to="to"
    :type="!to && as === 'button' ? 'button' : undefined"
    :class="
      cn(
        'flex w-full items-center gap-4 px-4 text-left',
        (to || as === 'button' || as === 'a') && 'state-layer cursor-pointer',
        dense ? (twoLine ? 'min-h-16' : 'min-h-12') : twoLine ? 'min-h-[72px]' : 'min-h-14',
        'py-2',
        props.class,
      )
    "
  >
    <slot name="leading">
      <span
        v-if="icon"
        class="relative inline-flex size-10 shrink-0 items-center justify-center rounded-full ring-1 ring-outline-variant"
        :class="tone === 'muted' ? 'bg-transparent text-on-surface-variant' : 'bg-surface text-on-surface'"
      >
        <component :is="icon" class="size-[18px]" :stroke-width="1.7" />
        <slot name="badge" />
      </span>
    </slot>
    <span class="flex min-w-0 flex-1 flex-col">
      <slot name="headline">
        <span class="truncate text-base font-ui medium:text-sm">{{ headline }}</span>
      </slot>
      <slot name="supporting">
        <span
          v-if="supporting"
          class="truncate text-sm text-on-surface-variant medium:text-xs"
          :class="monoSupporting ? 'font-mono' : ''"
        >
          {{ supporting }}
        </span>
      </slot>
    </span>
    <slot name="trailing" />
    <ChevronRight v-if="chevron" class="size-[18px] shrink-0 text-on-surface-variant/70" />
  </component>
</template>
