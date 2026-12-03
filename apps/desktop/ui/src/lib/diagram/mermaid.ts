// Drawing Mermaid sources (spec: chat-diagrams). Mermaid runs in a hidden same-origin frame
// (diagram.html, src/diagram/frame.ts) created on the first diagram: the app freezes
// Object.prototype in the main frame (Tauri freezePrototype), which breaks Mermaid's date
// library, and the frame keeps the 2 MB library out of the main bundle. Renders run one at a
// time because Mermaid keeps global state (its configuration). Unit tests (jsdom loads no
// frames) import the library directly; it is mocked there.
import { mermaidConfig, readPalette, resolvedScheme } from './theme'

type Renderer = (id: string, source: string, configJson: string) => Promise<string>

let loading: Promise<Renderer> | null = null

function frameRenderer(): Promise<Renderer> {
  return new Promise((resolve, reject) => {
    const f = document.createElement('iframe')
    f.src = new URL('diagram.html', document.baseURI).href
    f.title = 'Mermaid'
    f.tabIndex = -1
    f.setAttribute('aria-hidden', 'true')
    f.dataset.testid = 'mermaid-frame'
    Object.assign(f.style, { position: 'fixed', left: '-10000px', top: '0', width: '1200px', height: '900px', border: '0', visibility: 'hidden' })
    f.onload = () => {
      const r = f.contentWindow?.lhRenderMermaid
      if (r) resolve(r)
      else reject(new Error('the diagram frame did not start'))
    }
    f.onerror = () => reject(new Error('the diagram frame did not load'))
    document.body.append(f)
  })
}

async function directRenderer(): Promise<Renderer> {
  const m = (await import('mermaid')).default
  return async (id, source, configJson) => {
    m.initialize(JSON.parse(configJson))
    return (await m.render(id, source)).svg
  }
}

/** The renderer, set up once. */
export function loadMermaid(): Promise<Renderer> {
  loading ??= import.meta.env.MODE === 'test' ? directRenderer() : frameRenderer()
  loading.catch(() => {
    loading = null
  })
  return loading
}

let queue: Promise<unknown> = Promise.resolve()
let seq = 0

/** Draw `source` in the current theme; the SVG markup, or a rejection when it cannot be drawn. */
export function renderMermaid(source: string): Promise<string> {
  const run = async () => {
    const render = await loadMermaid()
    const config = JSON.stringify(mermaidConfig(resolvedScheme(), readPalette()))
    return render(`lh-mermaid-${++seq}`, source, config)
  }
  const p = queue.then(run, run)
  queue = p.catch(() => undefined)
  return p
}

const KIND_NAMES: Record<string, string> = {
  gantt: 'диаграмма Ганта',
  mindmap: 'карта',
  flowchart: 'схема',
  graph: 'схема',
  timeline: 'хронология',
  sequenceDiagram: 'последовательность',
  pie: 'круговая диаграмма',
}

/** The diagram's title (front matter `title:`, a `title …` or `accTitle: …` line), else a
 * name of its type, else «диаграмма». */
export function diagramTitle(source: string): string {
  const lines = source.split('\n').map((l) => l.trim())
  for (const l of lines) {
    const m = l.match(/^(?:title:?|accTitle\s*:)\s+(.+)$/) ?? l.match(/^title:\s*(.+)$/)
    if (m && m[1].trim()) return m[1].trim().replace(/^["']|["']$/g, '')
  }
  const first = lines.find((l) => l && l !== '---' && !l.startsWith('%%') && !/^[a-zA-Z]+:/.test(l))
  const kind = first?.split(/\s+/)[0] ?? ''
  return KIND_NAMES[kind] ?? 'диаграмма'
}

/** A file name stem from a title. */
export function fileStem(title: string): string {
  const s = title
    .replace(/[\\/:*?"<>|]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 80)
  return s || 'diagram'
}
