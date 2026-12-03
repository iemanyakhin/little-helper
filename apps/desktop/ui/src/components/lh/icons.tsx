import type { ComponentProps } from 'react'

// The 16×16 outline icons of docs/design/prototypes/screens.js (one stroke width), so the
// navigation looks exactly like the approved prototypes.
const P = {
  today: (
    <>
      <circle cx="8" cy="8" r="3" />
      <path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1" />
    </>
  ),
  inbox: (
    <>
      <path d="M2 9h3l1 2h4l1-2h3" />
      <path d="M3.6 3h8.8L14 9v3.5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V9z" />
    </>
  ),
  next: (
    <>
      <path d="M6.5 4h7.5M6.5 8h7.5M6.5 12h7.5" />
      <path d="M2 4l1 1 1.6-2M2 8.5h2.5M2 12.5h2.5" />
    </>
  ),
  goals: (
    <>
      <circle cx="8" cy="8" r="6" />
      <circle cx="8" cy="8" r="3.2" />
      <circle cx="8" cy="8" r=".6" />
    </>
  ),
  review: <path d="M2.5 3.5h11M2.5 8h7M2.5 12.5h5M11 11l1.5 1.5L15 10" />,
  chat: <path d="M3 2.5h10a1 1 0 0 1 1 1V10a1 1 0 0 1-1 1H7.5L4.5 13.5V11H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z" />,
  memory: (
    <>
      <path d="M8 2 2 5l6 3 6-3z" />
      <path d="M2 8l6 3 6-3M2 11l6 3 6-3" />
    </>
  ),
  people: (
    <>
      <circle cx="6" cy="5.5" r="2.5" />
      <path d="M1.5 13.5a4.5 4.5 0 0 1 9 0" />
      <path d="M10.5 3.2a2.5 2.5 0 0 1 0 4.6M12 9.6a4.5 4.5 0 0 1 2.5 3.9" />
    </>
  ),
  settings: (
    <>
      <path d="M2 4h6M11 4h3M2 8h2M7 8h7M2 12h8M13 12h1" />
      <circle cx="9.5" cy="4" r="1.5" />
      <circle cx="5.5" cy="8" r="1.5" />
      <circle cx="11.5" cy="12" r="1.5" />
    </>
  ),
  activity: <path d="M1.5 8.5h3l2-5 3 9 2-4h3" />,
  models: (
    <>
      <rect x="4" y="4" width="8" height="8" rx="1" />
      <path d="M6.5 6.5h3v3h-3zM6 1.5V4M10 1.5V4M6 12v2.5M10 12v2.5M1.5 6H4M1.5 10H4M12 6h2.5M12 10h2.5" />
    </>
  ),
  permissions: (
    <>
      <path d="M8 1.5 3 3.5v4c0 3.2 2.1 5.6 5 7 2.9-1.4 5-3.8 5-7v-4z" />
      <path d="M6 8l1.5 1.5L10.5 6.5" />
    </>
  ),
  extensions: <path d="M3 5.5h3V4a1.5 1.5 0 0 1 3 0v1.5h3v3h-1.5a1.5 1.5 0 0 0 0 3H12v3H3v-3h1.5a1.5 1.5 0 0 0 0-3H3z" />,
  mcplog: <path d="M6 1.5v3M10 1.5v3M4 4.5h8v3a4 4 0 0 1-8 0zM8 11.5v3" />,
  search: (
    <>
      <circle cx="7" cy="7" r="4.5" />
      <path d="M10.4 10.4 14 14" />
    </>
  ),
  quick: <path d="M9 1.5 3 9h5l-1 5.5L13 7H8z" />,
  plus: <path d="M8 3v10M3 8h10" />,
  clip: <path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5l5.3-5.3a2.1 2.1 0 0 1 3 3L6.5 11a1.1 1.1 0 0 1-1.5-1.5L10 4.5" />,
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  send: <path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" />,
  stop: <rect x="4" y="4" width="8" height="8" rx="1.5" />,
  sidebar: (
    <>
      <rect x="2" y="3" width="12" height="10" rx="1.5" />
      <path d="M6 3v10" />
    </>
  ),
  back: <path d="M10 3 5 8l5 5" />,
  pin: <path d="M9.5 2 14 6.5l-2.5.8-2.5 2.5.3 3L8 14 2 8l1.2-1.3 3 .3 2.5-2.5z" />,
  chevronDown: <path d="M4 6l4 4 4-4" />,
  lock: (
    <>
      <rect x="3.5" y="7" width="9" height="6.5" rx="1.2" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
    </>
  ),
  folder: <path d="M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z" />,
} as const

export type IconName = keyof typeof P

export function Icon({ name, size = 16, ...props }: { name: IconName; size?: number } & ComponentProps<'svg'>) {
  return (
    <svg
      viewBox="0 0 16 16"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
      focusable="false"
      {...props}
    >
      {P[name]}
    </svg>
  )
}
