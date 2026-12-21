<script setup lang="ts">
import { computed } from 'vue'
import { signalLevel } from '@/lib/wifi'

/** Four signal bars followed by the value in dBm. */
const props = defineProps<{ dbm: number }>()
const level = computed(() => signalLevel(props.dbm))
</script>

<template>
  <span class="inline-flex items-center gap-2 font-mono text-[0.84375rem] whitespace-nowrap tabular">
    <span class="inline-flex h-3.5 items-end gap-0.5" aria-hidden="true">
      <span
        v-for="i in 4"
        :key="i"
        class="w-[3px] rounded-[1px]"
        :class="i <= level ? 'bg-on-surface' : 'bg-on-surface/20'"
        :style="{ height: `${25 * i}%` }"
      />
    </span>
    {{ dbm }} dBm
  </span>
</template>
