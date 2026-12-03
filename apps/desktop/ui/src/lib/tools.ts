// Display names of tools (change tool-display-names). The catalog lives in Rust
// (`crates/lh-core/src/tool_names.rs`, generated into catalog.gen.json) and is shared with
// Telegram; MCP tools (`mcp__<server>__<tool>`) are «<server> · <tool>».

import catalog from '@/lib/catalog.gen.json'

const TOOLS = catalog.tools as Record<string, { name: string; about: string }>

/** `[server, tool]` of an MCP tool name. */
export function mcpParts(id: string): [string, string] | null {
  const m = /^mcp__(.+?)__(.+)$/.exec(id)
  return m ? [m[1], m[2]] : null
}

/** How a person sees the tool: the catalog name, «server · tool» for MCP, else the id. */
export function toolName(id: string): string {
  const known = TOOLS[id]
  if (known) return known.name
  const mcp = mcpParts(id)
  if (mcp) return `${mcp[0]} · ${mcp[1].replaceAll('_', ' ')}`
  return id
}

/** One-line description of a built-in tool. */
export function toolAbout(id: string): string | undefined {
  return TOOLS[id]?.about
}

/** Whether the catalog names this tool (MCP tools are named by their server). */
export const hasToolName = (id: string) => id in TOOLS || mcpParts(id) !== null
