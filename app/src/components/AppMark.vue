<script setup lang="ts">
import { useId } from 'vue'

/**
 * Tabalong NetTools mark: a signal trace on a dark tile. The spectrum stroke
 * is one of the few places the Antigravity gradient is allowed (brand moment).
 */
withDefaults(defineProps<{ size?: number }>(), { size: 28 })
const gid = `mark-${useId()}`
</script>

<template>
  <svg :width="size" :height="size" viewBox="0 0 32 32" aria-hidden="true" class="shrink-0">
    <defs>
      <linearGradient :id="gid" x1="5" y1="0" x2="27" y2="0" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#3279f9" />
        <stop offset=".22" stop-color="#4fa3ff" />
        <stop offset=".46" stop-color="#34a853" />
        <stop offset=".7" stop-color="#fbbc04" />
        <stop offset="1" stop-color="#ea4335" />
      </linearGradient>
    </defs>
    <rect width="32" height="32" rx="9" class="fill-[var(--grey-1200)] dark:fill-[var(--grey-1000)]" />
    <rect
      x=".5"
      y=".5"
      width="31"
      height="31"
      rx="8.5"
      fill="none"
      class="stroke-transparent dark:stroke-[var(--outline)]"
    />
    <path
      d="M5 17.5h4.5l3-7.5 4.5 13 3.5-9.5 2 4H27"
      fill="none"
      :stroke="`url(#${gid})`"
      stroke-width="2.4"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
</template>
