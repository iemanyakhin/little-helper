import { Code, Copy, Download } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { Button } from '@/components/ui/button'
import { toast } from '@/components/ui/toast'
import { pngDataUrl, saveFile, svgFile } from '@/lib/diagram/export'
import { diagramTitle, fileStem, renderMermaid } from '@/lib/diagram/mermaid'
import { readPalette, resolvedScheme } from '@/lib/diagram/theme'
import { copyText } from '@/pages/settings-keys'
import { t } from '@/strings'

// A ```mermaid block of an answer drawn as a diagram (spec: chat-diagrams). Mermaid is
// loaded on the first diagram; a source it cannot draw stays a code block with a note. The
// diagram is redrawn when the theme changes. The SVG comes from Mermaid's strict renderer
// (labels sanitized, no scripts, SVG text labels) and is the only markup the chat inserts.

/** Changes of the theme in force: `data-theme` on <html> and the OS scheme. */
function subscribeScheme(cb: () => void): () => void {
  const mo = new MutationObserver(cb)
  mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
  const mq = window.matchMedia?.('(prefers-color-scheme: dark)')
  mq?.addEventListener?.('change', cb)
  return () => {
    mo.disconnect()
    mq?.removeEventListener?.('change', cb)
  }
}

export function useScheme(): 'light' | 'dark' {
  return useSyncExternalStore(subscribeScheme, () => resolvedScheme())
}

type State = { kind: 'drawing' } | { kind: 'ok'; svg: string } | { kind: 'failed' }

export function MermaidDiagram({ source }: { source: string }) {
  const scheme = useScheme()
  const [state, setState] = useState<State>({ kind: 'drawing' })
  const [showCode, setShowCode] = useState(false)
  const host = useRef<HTMLDivElement>(null)
  const title = diagramTitle(source)

  useEffect(() => {
    let alive = true
    renderMermaid(source).then(
      (svg) => alive && setState({ kind: 'ok', svg }),
      (e: unknown) => {
        // the reason stays in the console for diagnosis; the person sees the note
        console.warn('diagram not drawn:', e instanceof Error ? e.message : e)
        if (alive) setState({ kind: 'failed' })
      },
    )
    return () => {
      alive = false
    }
  }, [source, scheme])

  // a layout effect: the SVG is in the canvas in the same commit that shows it (a passive
  // effect left an empty role="img" visible for a moment — and to tests polling the DOM)
  useLayoutEffect(() => {
    if (state.kind === 'ok' && host.current) host.current.innerHTML = state.svg
  }, [state, showCode])

  if (state.kind === 'failed') {
    return (
      <div className="mb-2" data-testid="diagram-failed">
        <pre className="code">{source}</pre>
        <p className="m-0 mt-1 text-small text-fg-3">{t.diagramFailed}</p>
      </div>
    )
  }

  const save = async (ext: 'svg' | 'png') => {
    if (state.kind !== 'ok') return
    const name = `${fileStem(title)}.${ext}`
    try {
      const contents = ext === 'svg' ? svgFile(state.svg) : await pngDataUrl(state.svg, readPalette()?.surface ?? (scheme === 'dark' ? '#000000' : '#ffffff'))
      const path = await saveFile(name, contents, ext === 'png')
      toast({ title: path ? t.diagramSaved(path) : t.diagramDownloaded, variant: 'success' })
    } catch {
      toast({ title: t.diagramSaveFailed, variant: 'danger' })
    }
  }

  const copy = async () => {
    const ok = await copyText(source)
    toast({ title: ok ? t.copied : t.copyFailed, variant: ok ? 'success' : 'danger' })
  }

  return (
    <figure className="diagram mb-2" data-testid="diagram" data-scheme={scheme}>
      <div role="toolbar" aria-label={t.diagramToolbar} className="diagram-toolbar">
        <Button size="sm" variant="ghost" aria-pressed={showCode} onClick={() => setShowCode((v) => !v)}>
          <Code aria-hidden />
          {t.diagramCode}
        </Button>
        <Button size="sm" variant="ghost" onClick={copy}>
          <Copy aria-hidden />
          {t.diagramCopy}
        </Button>
        <Button size="sm" variant="ghost" disabled={state.kind !== 'ok'} onClick={() => save('svg')} aria-label={`${t.diagramExport} ${t.diagramSvg}`}>
          <Download aria-hidden />
          {t.diagramSvg}
        </Button>
        <Button size="sm" variant="ghost" disabled={state.kind !== 'ok'} onClick={() => save('png')} aria-label={`${t.diagramExport} ${t.diagramPng}`}>
          <Download aria-hidden />
          {t.diagramPng}
        </Button>
      </div>
      {showCode ? (
        <pre className="code" data-testid="diagram-code">
          {source}
        </pre>
      ) : state.kind === 'ok' ? (
        <div ref={host} role="img" aria-label={t.diagramLabel(title)} className="diagram-canvas" />
      ) : (
        <p className="m-0 p-3 text-small text-fg-3" aria-live="polite">
          {t.diagramDrawing}
        </p>
      )}
    </figure>
  )
}
