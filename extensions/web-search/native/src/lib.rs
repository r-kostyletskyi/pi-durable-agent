//! The native half of `web.tsx`: `web_search`'s mark is Lucide's search.

use pi_durable_agent_native_sdk::rune::Icon;
use pi_durable_agent_native_sdk::{TOOL_ICONS, ToolIcon, register};

/// Lucide's `search`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static SEARCH: Icon = Icon {
    name: "lucide-search",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/></g>"#,
};

register!(TOOL_ICONS: ToolIcon = [ToolIcon { tool: "web_search", icon: &SEARCH }]);
