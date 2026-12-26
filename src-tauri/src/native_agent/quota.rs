//! Only inspect native error envelopes. Never classify a user's prompt,
//! a tool failure, ordinary assistant prose or a usage warning as a stop.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Quota(pub Option<u64>);

fn instant(value: &Value) -> Option<u64> {
    let ms = if let Some(n) = value.as_u64().or_else(|| value.as_str()?.parse().ok()) {
        if n < 10_000_000_000 {
            n.checked_mul(1000)?
        } else {
            n
        }
    } else {
        let date = time::OffsetDateTime::parse(
            value.as_str()?,
            &time::format_description::well_known::Rfc3339,
        )
        .ok()?;
        u64::try_from(date.unix_timestamp())
            .ok()?
            .checked_mul(1000)?
    };
    (1_500_000_000_000..4_102_444_800_000)
        .contains(&ms)
        .then_some(ms)
}

pub(super) fn reset(v: &Value) -> Option<u64> {
    ["resetsAt", "resets_at", "reset_at", "resetAt", "resetAtMs"]
        .iter()
        .find_map(|key| instant(&v[*key]))
}

pub(super) fn error(v: &Value) -> Option<Quota> {
    let text = v
        .as_str()
        .or_else(|| v["message"].as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let known = [
        v.as_str(),
        v["code"].as_str(),
        v["type"].as_str(),
        v["codexErrorInfo"].as_str(),
    ]
    .into_iter()
    .flatten()
    .any(|code| {
        matches!(
            code,
            "usageLimitExceeded"
                | "usage_limit_reached"
                | "quota_exceeded"
                | "insufficient_quota"
                | "usage_limit_exceeded"
                | "credit_balance_too_low"
        )
    });
    let message = [
        "you've hit your limit",
        "you’ve hit your limit",
        "you've hit your usage limit",
        "you’ve hit your usage limit",
        "you have reached your usage limit",
        "you've reached your usage limit",
        "you've hit your session limit",
        "you've hit your weekly limit",
        "claude ai usage limit reached",
        "usage limit reached",
        "quota exhausted",
        "quota exceeded",
        "insufficient balance",
        "credit balance is too low",
        "额度已耗尽",
        "余额不足",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix));
    (known || message).then(|| Quota(reset(v)))
}

pub(super) fn claude(event: &Value, text: &str) -> Option<Quota> {
    let e = &event["error"];
    let synthetic = event["isApiErrorMessage"] == true
        || event["is_error"] == true
        || event["message"]["model"] == "<synthetic>"
        || !e.is_null();
    if !synthetic {
        return None;
    }
    error(e)
        .or_else(|| error(&Value::String(text.trim().into())))
        .map(|q| Quota(q.0.or_else(|| reset(event))))
}

pub(super) fn codex(turn: &Value) -> Option<Quota> {
    if !matches!(
        turn["status"].as_str(),
        Some("failed" | "completed" | "interrupted")
    ) {
        return None;
    }
    error(&turn["error"]).map(|q| Quota(q.0.or_else(|| reset(turn))))
}

/// Account counters alone never identify the cause of a turn ending.
pub(super) fn exhausted_window(limits: &Value) -> Option<u64> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|key| {
            let window = &limits[*key];
            if window["usedPercent"].as_f64()? < 100.0 {
                return None;
            }
            reset(window)
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn native_quota_needs_terminal_evidence() {
        assert_eq!(
            codex(
                &json!({"status":"failed","error":{"codexErrorInfo":"usageLimitExceeded","resetsAt":1900000000}})
            ),
            Some(Quota(Some(1900000000000)))
        );
        assert_eq!(
            codex(
                &json!({"status":"completed","error":{"message":"You've hit your usage limit."}})
            ),
            Some(Quota(None))
        );
        for code in [
            "contextWindowExceeded",
            "rate_limit_error",
            "serverOverloaded",
        ] {
            assert_eq!(error(&json!({"code":code,"resetsAt":1900000000})), None);
        }
        assert_eq!(
            claude(&json!({"type":"assistant"}), "You've hit your limit"),
            None
        );
        assert_eq!(
            claude(
                &json!({"isApiErrorMessage":true,"error":"rate_limit"}),
                "You've hit your limit · resets 4pm"
            ),
            Some(Quota(None))
        );
        assert_eq!(
            reset(&json!({"resetsAt":"2030-01-01T00:00:00Z"})),
            Some(1893456000000)
        );
        assert_eq!(reset(&json!({"resetsAt":42})), None);
        assert_eq!(
            exhausted_window(&json!({"primary":{"usedPercent":99,"resetsAt":1900000000}})),
            None
        );
        assert_eq!(
            exhausted_window(&json!({"primary":{"usedPercent":100,"resetsAt":1800000000},
            "secondary":{"usedPercent":100,"resetsAt":1900000000}})),
            Some(1900000000000)
        );
    }
}

#[test]
fn quota_task_stops_with_an_explicit_reason_and_no_output() {
    use super::NativeAgentTaskStateV1 as State;
    let mut service = super::NativeAgentServiceV1::default();
    let mut status = service
        .queue_remote_task("quota-test", "host:remote", "/workspace", "test")
        .unwrap();
    status.state = State::Running;
    super::apply_native_outcome(
        &mut status,
        super::NativeTurnOutcomeV1::QuotaExhausted(Some(1893456000000)),
        None,
        None,
    );
    assert_eq!(status.state, State::Failed);
    assert_eq!(status.code.as_deref(), Some("native_agent_quota_exhausted"));
    assert_eq!(status.result.as_deref(), Some("2030-01-01T00:00:00Z"));
    assert!(status.output.is_none());
}
