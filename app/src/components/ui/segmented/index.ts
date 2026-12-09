export { default as SegmentedButtons } from './SegmentedButtons.vue'
export interface SegmentOption<V extends string = string> {
  value: V
  label: string
  icon?: import('vue').Component
}
