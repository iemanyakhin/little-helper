import { ChevronRight, LoaderCircle } from 'lucide-react'
import { memo } from 'react'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { t } from '@/shared/strings'
import type { ToolCall } from '@/shared/types'

export const ToolCallLine = memo(function ToolCallLine({ tool }: { tool: ToolCall }) {
  const running = tool.status === 'running'
  return (
    <Collapsible className="group/tool text-small text-text-2" data-testid="tool-line">
      <CollapsibleTrigger
        className="flex items-center gap-1.5 rounded-sm px-1 -mx-1 h-6 hover:bg-hover focus-visible:outline-2 focus-visible:outline-ring"
        aria-label={`${tool.label}. ${t.toolShow}`}
      >
        {running ? (
          <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
        ) : (
          <ChevronRight className="size-3.5 transition-transform group-data-[state=open]/tool:rotate-90" aria-hidden />
        )}
        <span>{tool.label}</span>
        <span className="text-text-3">· {running ? t.toolRunning : tool.summary}</span>
      </CollapsibleTrigger>
      <CollapsibleContent>
        <pre className="mt-1 ml-5 rounded-sm bg-surface px-2 py-1.5 font-mono text-small whitespace-pre-wrap">
          {tool.name} {tool.detail}
          {tool.ms ? <span className="text-text-3 tabular"> · {tool.ms} мс</span> : null}
        </pre>
      </CollapsibleContent>
    </Collapsible>
  )
})
