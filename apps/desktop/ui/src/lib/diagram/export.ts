// Diagram export (spec: chat-diagrams, "Diagram toolbar and export"): SVG markup as a file,
// PNG drawn on a canvas at 2×. In the app the command `save_export` writes it to Downloads;
// in a browser an <a download> is clicked.
import { inApp, invoke } from '@/lib/api'

declare module '@/lib/api' {
  interface Commands {
    save_export: [{ name: string; contents: string; base64: boolean }, string]
  }
}

/** A standalone SVG file. */
export function svgFile(svg: string): string {
  const body = svg.includes('xmlns="http://www.w3.org/2000/svg"') ? svg : svg.replace('<svg', '<svg xmlns="http://www.w3.org/2000/svg"')
  return `<?xml version="1.0" encoding="UTF-8"?>\n${body}`
}

/** Width and height of the drawn SVG (viewBox, else attributes, else 800×600). */
export function svgSize(svg: string): { width: number; height: number } {
  const vb = svg.match(/viewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)\s*"/)
  if (vb) return { width: Number(vb[1]), height: Number(vb[2]) }
  const w = svg.match(/<svg[^>]*\swidth="([\d.]+)/)
  const h = svg.match(/<svg[^>]*\sheight="([\d.]+)/)
  return { width: Number(w?.[1] ?? 800), height: Number(h?.[1] ?? 600) }
}

/** The SVG with a fixed pixel size (Mermaid draws `width="100%"` with a max-width style). */
export function sizedSvg(svg: string, width: number, height: number): string {
  const doc = new DOMParser().parseFromString(svgFile(svg), 'image/svg+xml')
  const root = doc.documentElement
  if (root.nodeName !== 'svg') return svgFile(svg)
  root.setAttribute('width', String(width))
  root.setAttribute('height', String(height))
  root.removeAttribute('style')
  return new XMLSerializer().serializeToString(doc)
}

/** The diagram as a PNG data URL, `scale`× its size, on `background`. */
export function pngDataUrl(svg: string, background: string, scale = 2): Promise<string> {
  const { width, height } = svgSize(svg)
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.onload = () => {
      const canvas = document.createElement('canvas')
      canvas.width = Math.ceil(width * scale)
      canvas.height = Math.ceil(height * scale)
      const ctx = canvas.getContext('2d')
      if (!ctx) return reject(new Error('no canvas'))
      ctx.fillStyle = background
      ctx.fillRect(0, 0, canvas.width, canvas.height)
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
      resolve(canvas.toDataURL('image/png'))
    }
    img.onerror = () => reject(new Error('the SVG cannot be drawn'))
    img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sizedSvg(svg, width, height))}`
  })
}

/** Save a file: in the app to Downloads (the path), in a browser as a download (null). */
export async function saveFile(name: string, contents: string, base64: boolean): Promise<string | null> {
  if (inApp()) return invoke('save_export', { name, contents, base64 })
  const a = document.createElement('a')
  a.href = base64 ? contents : URL.createObjectURL(new Blob([contents], { type: 'image/svg+xml' }))
  a.download = name
  a.rel = 'noopener'
  document.body.append(a)
  a.click()
  a.remove()
  if (!base64) setTimeout(() => URL.revokeObjectURL(a.href), 10_000)
  return null
}
