//! The native half of `web.tsx`: a `codemode` call's script as a JavaScript code block.

use pi_durable_agent_native_sdk::rune::El;
use pi_durable_agent_native_sdk::serde_json::Value;
use pi_durable_agent_native_sdk::{Half, Host, ToolCx, ToolView};

fn args<S>(_: &S, cx: &ToolCx<'_>, args: &Value) -> Option<El> {
    let code = args.get("code")?.as_str()?;
    Some((cx.code_block)(code, "js"))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        tool_views: vec![ToolView {
            tool: "codemode",
            args: args::<S>,
        }],
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use pi_durable_agent_native_sdk::rune::text;
    use pi_durable_agent_native_sdk::serde_json::json;

    use super::*;

    #[test]
    fn only_a_string_script_is_drawn() {
        let cx = ToolCx {
            key: "step",
            code_block: &|code, lang| text(format!("{lang}:{code}")),
            framed: &|_, _, body| body,
        };
        assert!(args(&(), &cx, &json!({ "code": "1 + 1" })).is_some());
        assert!(args(&(), &cx, &json!({ "code": 1 })).is_none());
        assert!(args(&(), &cx, &json!({})).is_none());
    }
}
