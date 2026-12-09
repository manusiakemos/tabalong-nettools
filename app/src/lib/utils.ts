import { type ClassValue, clsx } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

/**
 * tailwind-merge taught about the Antigravity scales added in style.css, so
 * e.g. `text-md` is treated as a font size (not a colour) and `font-ui` as a
 * font weight when classes are merged.
 */
const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      text: ['md'],
      'font-weight': ['ui'],
    },
  },
})

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs))
}
