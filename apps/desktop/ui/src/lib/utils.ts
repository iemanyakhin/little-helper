import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

// Our font sizes (text-body, text-small, …) and shadows (shadow-1…3) are custom theme
// keys; without this tailwind-merge would take `text-body` for a colour and drop it
// next to `text-fg`.
const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      text: ['caption', 'small', 'body', 'body-lg', 'title-sm', 'title', 'display'],
      shadow: ['1', '2', '3'],
      radius: ['xs', 'sm', 'md', 'lg', 'full'],
    },
  },
})

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs))
}
