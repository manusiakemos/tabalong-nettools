import { cva, type VariantProps } from 'class-variance-authority'

export { default as Button } from './Button.vue'

/**
 * Antigravity `.btn`: always a pill, 44 px for main actions, 36 px in dense
 * areas (still 44 px on compact screens for touch). Press scales to .98.
 */
export const buttonVariants = cva(
  [
    'relative isolate inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-full border border-transparent',
    'text-sm font-ui select-none transition-[background-color,border-color,color,transform] duration-150 ease-out-quad',
    'active:scale-[.98] disabled:pointer-events-none disabled:active:scale-100',
    "[&_svg]:pointer-events-none [&_svg:not([class*='size-'])]:size-[18px] [&_svg]:shrink-0",
  ],
  {
    variants: {
      variant: {
        default: 'bg-primary text-on-primary hover:bg-primary-hover disabled:bg-disabled disabled:text-on-disabled',
        /** Monochrome on purpose: the label and icon carry the meaning, not red fill. */
        destructive: 'bg-primary text-on-primary hover:bg-primary-hover disabled:bg-disabled disabled:text-on-disabled',
        secondary:
          'border-outline-variant bg-secondary text-on-surface hover:bg-secondary-hover disabled:bg-disabled disabled:text-on-disabled',
        outline: 'border-outline bg-transparent text-on-surface hover:bg-state-hover active:bg-state-pressed disabled:opacity-40',
        ghost:
          'bg-transparent text-on-surface-variant hover:bg-state-hover hover:text-on-surface active:bg-state-pressed disabled:opacity-40',
        link: 'h-auto px-0 text-on-surface underline-offset-4 hover:underline',
      },
      size: {
        default: 'h-11 px-6',
        sm: 'h-11 px-4 medium:h-9',
        lg: 'h-12 px-7 text-base',
        icon: 'size-11',
        'icon-sm': 'size-11 medium:size-9',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  },
)

export type ButtonVariants = VariantProps<typeof buttonVariants>
