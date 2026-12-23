use super::FeatureView;
pub(crate) const VIEW: FeatureView = FeatureView {
    id: "mcp",
    title: "MCP servers",
    record_kind: Some(ansa_alpha::MCP_SERVER_RECORD_KIND),
    state: "Scaffold",
    owner: "views/mcp.rs",
};
