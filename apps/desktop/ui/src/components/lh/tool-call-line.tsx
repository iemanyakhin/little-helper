import { AlertCircle, Ban, ChevronRight, Hand, Loader2 } from 'lucide-react'
import { memo, useId, useState } from 'react'
import { Extended, useMode } from '@/app/mode'
import { cn } from '@/lib/utils'
import type { ToolCall } from '@/lib/types'
import { t } from '@/strings'

// One collapsed line per tool call («Ищу в памяти · 2 источника»). Details mount only
// when opened (ADR 0007: a full Collapsible per line costs ~10 MB per 400 lines).
// Extended mode adds the duration and the raw arguments.
export const ToolCallLine = memo(function ToolCallLine({ tool }: { tool: ToolCall }) {
  const [open, setOpen] = useState(false)
  const [mode] = useMode()
  const id = useId()
  const running = tool.status === 'running'
  const failed = tool.status === 'error'
  const hasDetails = Boolean(tool.detail || (mode === 'extended' && tool.args))
  return (
    <div className="text-body" data-testid="tool-line">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        disabled={!hasDetails}
        onClick={() => setOpen((o) => !o)}
        className="inline-flex max-w-full cursor-default items-center gap-2 rounded-xs py-0.5 text-left text-fg-2 hover:text-fg disabled:hover:text-fg-2"
      >
        {running ? (
          <Loader2 className="size-3.5 shrink-0 animate-spin" aria-hidden />
        ) : failed ? (
          <AlertCircle className="size-3.5 shrink-0 text-danger-fg" aria-hidden />
        ) : tool.status === 'waiting' ? (
          <Hand className="size-3.5 shrink-0 text-attention-fg" aria-hidden />
        ) : tool.status === 'cancelled' ? (
          <Ban className="size-3.5 shrink-0" aria-hidden />
        ) : (
          <ChevronRight
            className={cn('size-3.5 shrink-0 transition-transform duration-(--lh-duration-base)', open && 'rotate-90')}
            aria-hidden
          />
        )}
        <span className="truncate">{tool.label}</span>
        <span className="truncate text-fg-2">
          · {running ? t.toolRunning : failed ? (tool.summary ?? t.toolError) : tool.summary}
        </span>
        <Extended>
          {tool.ms !== undefined && <span className="text-small text-fg-2 tabular">{tool.ms} мс</span>}
        </Extended>
      </button>
      {open && (
        <div id={id} className="mt-1 ml-1.5 flex flex-col gap-1 border-l border-line pl-4 text-fg-2">
          {tool.detail && <p className="m-0 whitespace-pre-wrap">{tool.detail}</p>}
          <Extended>
            {tool.args && (
              <pre className="m-0 overflow-auto rounded-sm bg-inset p-2 font-mono text-small text-fg">
                <span className="sr-only">{t.toolArgs}: </span>
                {tool.name} {tool.args}
              </pre>
            )}
          </Extended>
        </div>
      )}
    </div>
  )
})
