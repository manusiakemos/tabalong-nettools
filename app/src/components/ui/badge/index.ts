import { cva, type VariantProps } from 'class-variance-authority'

export { default as Badge } from './Badge.vue'

/**
 * Status tags stay monochrome: a neutral 9px-radius tag (Antigravity `.tag`
 * shape) with a small coloured dot as the only accent. `default` is the dark
 * pill (`.badge-new`) for emphasis such as "This device".
 */
export const badgeVariants = cva(
  'inline-flex h-6 items-center gap-1.5 whitespace-nowrap px-2 text-xs font-medium',
  {
    variants: {
      variant: {
        default: 'rounded-full bg-primary text-on-primary',
        secondary: 'rounded-[9px] bg-secondary text-on-surface',
        outline: 'rounded-[9px] border border-outline text-on-surface',
        success: 'rounded-[9px] bg-secondary text-on-surface',
        warning: 'rounded-[9px] bg-secondary text-on-surface',
        destructive: 'rounded-[9px] bg-secondary text-on-surface',
        info: 'rounded-[9px] bg-secondary text-on-surface',
        muted: 'rounded-[9px] bg-transparent text-on-surface-variant',
      },
    },
    defaultVariants: { variant: 'secondary' },
  },
)
export type BadgeVariants = VariantProps<typeof badgeVariants>

export const DOT: Partial<Record<NonNullable<BadgeVariants['variant']>, string>> = {
  success: 'bg-accent-green',
  warning: 'bg-accent-yellow',
  destructive: 'bg-accent-red',
  info: 'bg-accent-blue',
  muted: 'bg-on-surface-variant/50',
}
