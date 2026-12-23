use super::FeatureView;
pub(crate) const VIEW: FeatureView = FeatureView {
    id: "agents",
    title: "Agents",
    record_kind: Some(ansa_alpha::AGENT_CONVERSATION_RECORD_KIND),
    state: "Scaffold",
    owner: "views/agents.rs",
};
