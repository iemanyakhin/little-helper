// The diagram frame (diagram.html): Mermaid in its own realm. The chat calls
// `window.lhRenderMermaid(id, source, configJson)` on this frame and gets the SVG markup.
// The configuration arrives as JSON so every object Mermaid touches belongs to this realm.
import mermaid from 'mermaid'

declare global {
  interface Window {
    lhRenderMermaid?: (id: string, source: string, configJson: string) => Promise<string>
  }
}

window.lhRenderMermaid = async (id, source, configJson) => {
  mermaid.initialize(JSON.parse(configJson))
  try {
    const { svg } = await mermaid.render(id, source)
    return svg
  } finally {
    // Mermaid leaves its scratch element behind when a render fails
    document.getElementById(id)?.remove()
    document.getElementById(`d${id}`)?.remove()
  }
}
