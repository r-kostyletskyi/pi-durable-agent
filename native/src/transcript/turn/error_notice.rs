//! An answer that ended in an error, as web's alert: a danger wash with the provider's own message
//! and, beneath it, what else the provider said.

use rune::{El, col, icon, row, text};
use serde_json::Value;

use crate::theme::{Theme, text as type_};
use crate::ui::icons::CIRCLE_ALERT;

#[derive(Debug, PartialEq)]
struct ProviderError {
    title: String,
    detail: Option<String>,
    request_id: Option<String>,
}

/// Providers put their JSON body into the error message: show its message and request id, not the
/// braces. Ported from `web/src/lib/provider-error.ts`.
fn read_provider_error(raw: &str) -> ProviderError {
    let plain = || ProviderError {
        title: raw.to_owned(),
        detail: None,
        request_id: None,
    };
    let Some(start) = raw.find('{') else {
        return plain();
    };
    let Ok(Value::Object(body)) = serde_json::from_str::<Value>(&raw[start..]) else {
        return plain();
    };
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let inner = body.get("error").and_then(Value::as_object);
    let from_inner = |key: &str| text(inner.and_then(|inner| inner.get(key)));
    let Some(title) = from_inner("message").or_else(|| text(body.get("message"))) else {
        return plain();
    };
    let kind = from_inner("type").or_else(|| text(body.get("type")));
    let detail = [Some(raw[..start].trim().to_owned()), kind]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    ProviderError {
        title,
        detail: (!detail.is_empty()).then_some(detail),
        request_id: text(body.get("request_id")).or_else(|| text(body.get("requestId"))),
    }
}

/// Runs of white space, newlines included, as one space: what a browser does to the text of a span.
fn collapse(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn view(t: &Theme, key: &str, raw: &str) -> El {
    let error = read_provider_error(raw);
    let more = collapse(
        &[error.detail, error.request_id]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · "),
    );
    row()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .fill(t.danger.alpha(0.1))
        .role("alert")
        .child(icon(&CIRCLE_ALERT, 14.0).color(t.danger).mt(2.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(collapse(&error.title))
                        .font(type_::META)
                        .color(t.danger)
                        .wrap(),
                )
                .children(
                    (!more.is_empty())
                        .then(|| text(more).font(type_::CODE).color(t.faint).wrap_anywhere()),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_pulls_the_message_kind_and_request_id_out_of_a_provider_body() {
        let raw = r#"{"type":"error","error":{"details":null,"type":"overloaded_error","message":"Overloaded"},"request_id":"req_1"}"#;
        assert_eq!(
            read_provider_error(raw),
            ProviderError {
                title: "Overloaded".into(),
                detail: Some("overloaded_error".into()),
                request_id: Some("req_1".into())
            }
        );
    }

    #[test]
    fn white_space_runs_and_newlines_collapse_to_one_space_as_in_a_browser() {
        assert_eq!(
            collapse("fetch failed\n  at run (a.ts:1)\r\n\tcaused by x"),
            "fetch failed at run (a.ts:1) caused by x"
        );
        assert_eq!(collapse("  "), "");
    }

    #[test]
    fn it_keeps_a_status_prefix_and_leaves_plain_text_alone() {
        let raw = r#"529 {"error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        let error = read_provider_error(raw);
        assert_eq!(error.title, "Overloaded");
        assert_eq!(error.detail.as_deref(), Some("529 · overloaded_error"));

        for plain in ["fetch failed", "{broken"] {
            assert_eq!(read_provider_error(plain).title, plain);
        }
    }
}
