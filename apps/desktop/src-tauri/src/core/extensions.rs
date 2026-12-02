//! «Расширения» screen commands (spec: desktop-extensions): skills, MCP servers, routing and
//! budget (daemon APIs `/v1/skills`, `/v1/mcp/servers`, `/v1/routing`).

use std::time::Duration;

use lh_proto::mcp::{McpServerInfo, McpServerList, McpServerRemoved, McpToolList, NewMcpServer};
use lh_proto::routing::{RoutingPolicy, RoutingView};
use lh_proto::skills::{ImportReport, ImportSkills, SkillList, SkillRemoved};

use super::{Core, Result};

/// A git clone may take a while.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(300);

fn seg(s: &str) -> String {
    lh_client::encode(s)
}

impl Core {
    pub async fn skills_list(&self) -> Result<SkillList> {
        Ok(self.daemon().get("/v1/skills").await?)
    }

    pub async fn skills_import(&self, req: &ImportSkills) -> Result<ImportReport> {
        Ok(self
            .daemon()
            .post_with_timeout("/v1/skills", req, IMPORT_TIMEOUT)
            .await?)
    }

    pub async fn skill_remove(&self, name: &str) -> Result<SkillRemoved> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/skills/{}", seg(name)))
            .await?)
    }

    pub async fn mcp_servers(&self) -> Result<McpServerList> {
        Ok(self.daemon().get("/v1/mcp/servers").await?)
    }

    pub async fn mcp_server_add(&self, req: &NewMcpServer) -> Result<McpServerInfo> {
        Ok(self.daemon().post("/v1/mcp/servers", req).await?)
    }

    pub async fn mcp_server_remove(&self, name: &str) -> Result<McpServerRemoved> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/mcp/servers/{}", seg(name)))
            .await?)
    }

    pub async fn mcp_server_tools(&self, name: &str) -> Result<McpToolList> {
        Ok(self
            .daemon()
            .get(&format!("/v1/mcp/servers/{}/tools", seg(name)))
            .await?)
    }

    pub async fn routing_view(&self) -> Result<RoutingView> {
        Ok(self.daemon().get("/v1/routing").await?)
    }

    pub async fn routing_save(&self, policy: &RoutingPolicy) -> Result<RoutingView> {
        Ok(self.daemon().put("/v1/routing", policy).await?)
    }
}
