import { computed } from 'vue'
import { useMediaQuery } from '@vueuse/core'

/** MD3 window size classes: compact < 600, medium 600-839, expanded >= 840. */
export function useWindowClass() {
  const medium = useMediaQuery('(min-width: 600px)')
  const expanded = useMediaQuery('(min-width: 840px)')
  return {
    compact: computed(() => !medium.value),
    medium: computed(() => medium.value && !expanded.value),
    expanded,
    /** medium or larger */
    wide: medium,
  }
}
