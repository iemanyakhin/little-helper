import { useState } from 'react'
import { Empty, ErrorLine, Page, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { shortTime, truncate } from '@/lib/chat/format'
import { t } from '@/strings'

/** MCP log (Extended): requests of external clients to the memory (`/v1/mcp/log`). */
export function McpLogPage() {
  const { data, error, reload } = useLoad(() => invoke('mcp_log', { limit: 500 }))
  const [client, setClient] = useState('')
  const clients = [...new Set((data ?? []).map((e) => e.client))].sort()
  const rows = (data ?? []).filter((e) => !client || e.client === client)

  return (
    <Page
      wide
      title={t.navMcp}
      lead={t.mcpLead}
      actions={
        <>
          <NativeSelect aria-label={t.mcpClient} value={client} onChange={(e) => setClient(e.target.value)}>
            <option value="">{t.mcpAllClients}</option>
            {clients.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </NativeSelect>
          <Button size="sm" onClick={() => void reload()}>
            {t.refresh}
          </Button>
        </>
      }
    >
      {error && <ErrorLine text={error} />}
      {data && !data.length && <Empty>{t.mcpEmpty}</Empty>}
      {data && data.length > 0 && (
        <Table aria-label={t.navMcp}>
          <thead>
            <tr>
              <Th>{t.time}</Th>
              <Th>{t.mcpClient}</Th>
              <Th>{t.mcpTool}</Th>
              <Th>{t.mcpQuery}</Th>
              <Th num>{t.mcpResults}</Th>
            </tr>
          </thead>
          <tbody>
            {rows.map((e, i) => (
              <tr key={`${e.time}-${i}`} data-testid="mcp-row">
                <Td className="tabular">{shortTime(e.time)}</Td>
                <Td>{e.client}</Td>
                <Td className="font-mono text-small">{e.tool}</Td>
                <Td>{truncate(e.query, 120) || '—'}</Td>
                <Td num>{e.results}</Td>
              </tr>
            ))}
          </tbody>
        </Table>
      )}
    </Page>
  )
}
