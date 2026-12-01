-- add-memory-mcp-server: candidates proposed over MCP, and the MCP access log.
ALTER TABLE memory_candidates ADD COLUMN mcp_client TEXT; -- set for source `mcp:<client>`
CREATE TABLE mcp_access (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    time    TEXT NOT NULL,
    client  TEXT NOT NULL,
    tool    TEXT NOT NULL,
    query   TEXT NOT NULL,
    results INTEGER NOT NULL
);
CREATE INDEX mcp_access_time ON mcp_access (time);
