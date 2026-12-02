import { cn } from '@/lib/utils'
import type { Privacy } from '@/lib/types'
import { t } from '@/strings'

/** Where the data goes: always a dot and a text label, never colour alone. */
export function PrivacyBadge({ privacy, className }: { privacy: Privacy; className?: string }) {
  return (
    <span className={cn('inline-flex items-center gap-1.5 text-small whitespace-nowrap', className)}>
      <span
        aria-hidden
        className={cn('size-2 rounded-full', privacy === 'local' ? 'bg-success-solid' : 'bg-info-solid')}
      />
      <span className={privacy === 'local' ? 'text-local' : 'text-cloud'}>
        {privacy === 'local' ? t.privacyLocal : t.privacyCloud}
      </span>
    </span>
  )
}
