//! The native half of `web.tsx`: `fetch_content`'s mark is Lucide's globe.

use pi_durable_agent_native_sdk::rune::Icon;
use pi_durable_agent_native_sdk::{Half, Host, ToolIcon};

/// Lucide's `globe`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static GLOBE: Icon = Icon {
    name: "lucide-globe",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/></g>"#,
};

pub fn half<S: Host>() -> Half<S> {
    Half {
        tool_icons: vec![ToolIcon {
            tool: "fetch_content",
            icon: &GLOBE,
        }],
        ..Half::default()
    }
}
