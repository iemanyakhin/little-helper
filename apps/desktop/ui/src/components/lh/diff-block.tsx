import { cn } from '@/lib/utils'
import type { DiffLine } from '@/lib/types'

const SIGN = { add: '+', del: '−', ctx: ' ' } as const

export function DiffBlock({ path, lines }: { path?: string; lines: DiffLine[] }) {
  return (
    <figure className="m-0 overflow-hidden rounded-sm border border-line font-mono text-small" data-testid="diff">
      {path && <figcaption className="border-b border-line bg-inset px-3 py-1 text-fg-2">{path}</figcaption>}
      <pre className="m-0 overflow-x-auto py-1">
        {lines.map((l, i) => (
          <div
            key={i}
            className={cn(
              'px-3 whitespace-pre',
              l.kind === 'add' && 'bg-success-bg text-success-fg',
              l.kind === 'del' && 'bg-danger-bg text-danger-fg',
            )}
          >
            <span aria-hidden className="mr-2 select-none">
              {SIGN[l.kind]}
            </span>
            {l.kind !== 'ctx' && <span className="sr-only">{l.kind === 'add' ? 'добавлено: ' : 'удалено: '}</span>}
            {l.text || ' '}
          </div>
        ))}
      </pre>
    </figure>
  )
}
