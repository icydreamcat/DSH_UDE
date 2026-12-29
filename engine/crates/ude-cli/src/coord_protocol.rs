//! Pure validation and protocol invariants for Multi-Agent Coordination Base.
//! 1:1 Rust port of `coordinator/protocol.py`.

use serde_json::Value;

pub const HANDOFF_SCHEMA: &str = "waterlife-handoff/v1";
pub const RECEIPT_SCHEMA: &str = "waterlife-receipt/v1";
pub const CONSULT_SCHEMA: &str = "waterlife-consult/v1";

pub const AUTHORITIES: &[&str] = &["open_question", "design_promise", "hard_bound"];
pub const EVIDENCE_LEVELS: &[&str] = &["unverified", "derived", "measured", "observed"];
pub const EVIDENCE_REQUIRING_REF: &[&str] = &["observed", "measured"];
pub const PROMOTION_ROLES: &[&str] = &["pm", "lead", "human"];
pub const RECEIPT_STATUSES: &[&str] = &["done_my_part", "needs_decision", "unverified_handoff"];
pub const AGENT_ROLES: &[&str] = &["pm", "lead", "designer", "executor", "specialist", "reviewer", "admin"];
pub const CONSULT_ACTIONS: &[&str] = &["say", "pass"];

pub fn is_nonempty_str(val: Option<&Value>) -> bool {
    matches!(val.and_then(Value::as_str), Some(s) if !s.trim().is_empty())
}

fn authority_rank(auth: &str) -> Option<usize> {
    AUTHORITIES.iter().position(|&a| a == auth)
}

fn check_optional_nonempty(obj: &serde_json::Map<String, Value>, key: &str, prefix: &str, errors: &mut Vec<String>) {
    if let Some(v) = obj.get(key) {
        if !v.is_null() && !is_nonempty_str(Some(v)) {
            errors.push(format!("{prefix}.{key} must be a non-empty string when provided"));
        }
    }
}

pub fn validate_evidence_statement(evidence: &str, evidence_ref: Option<&Value>) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if !EVIDENCE_LEVELS.contains(&evidence) {
        errors.push(format!("evidence must be one of {EVIDENCE_LEVELS:?}, got {evidence:?}"));
    } else if EVIDENCE_REQUIRING_REF.contains(&evidence) && !is_nonempty_str(evidence_ref) {
        errors.push(format!("evidence={evidence:?} requires a non-empty evidence_ref"));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

pub fn validate_claim(claim: &Value) -> Result<(), Vec<String>> {
    let Some(obj) = claim.as_object() else {
        return Err(vec!["claim must be a JSON object".to_string()]);
    };
    let mut errors = Vec::new();
    if !is_nonempty_str(obj.get("text")) {
        errors.push("claim.text must be a non-empty string".to_string());
    }
    match obj.get("authority").and_then(Value::as_str) {
        Some(a) if authority_rank(a).is_some() => {}
        other => errors.push(format!("claim.authority must be one of {AUTHORITIES:?}, got {other:?}")),
    }
    match obj.get("evidence").and_then(Value::as_str) {
        Some(ev) if EVIDENCE_LEVELS.contains(&ev) => {
            if EVIDENCE_REQUIRING_REF.contains(&ev) && !is_nonempty_str(obj.get("evidence_ref")) {
                errors.push(format!("claim.evidence={ev:?} requires a non-empty evidence_ref"));
            }
        }
        other => errors.push(format!("claim.evidence must be one of {EVIDENCE_LEVELS:?}, got {other:?}")),
    }
    check_optional_nonempty(obj, "source", "claim", &mut errors);
    check_optional_nonempty(obj, "promoted_by", "claim", &mut errors);
    check_optional_nonempty(obj, "promotion_reason", "claim", &mut errors);
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

pub fn check_relay_integrity(orig_claim: &Value, relayed_claim: &Value, caller_role: &str) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if let Err(errs) = validate_claim(orig_claim) {
        errors.extend(errs.into_iter().map(|e| format!("orig_claim: {e}")));
    }
    if let Err(errs) = validate_claim(relayed_claim) {
        errors.extend(errs.into_iter().map(|e| format!("relayed_claim: {e}")));
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let orig_auth = orig_claim.get("authority").and_then(Value::as_str).unwrap_or("");
    let rel_auth = relayed_claim.get("authority").and_then(Value::as_str).unwrap_or("");
    if let (Some(orig_rank), Some(rel_rank)) = (authority_rank(orig_auth), authority_rank(rel_auth)) {
        if rel_rank > orig_rank {
            let has_promoter = is_nonempty_str(relayed_claim.get("promoted_by"));
            let has_reason = is_nonempty_str(relayed_claim.get("promotion_reason"));
            if !PROMOTION_ROLES.contains(&caller_role) {
                errors.push(format!(
                    "ERR_UNAUTHORIZED_PROMOTION: role {caller_role:?} cannot promote authority from {orig_auth:?} to {rel_auth:?}"
                ));
            } else if !(has_promoter && has_reason) {
                errors.push(format!(
                    "ERR_UNAUTHORIZED_PROMOTION: promoting authority from {orig_auth:?} to {rel_auth:?} requires explicit promoted_by and promotion_reason"
                ));
            }
        }
    }

    let orig_ev = orig_claim.get("evidence").and_then(Value::as_str).unwrap_or("");
    let rel_ev = relayed_claim.get("evidence").and_then(Value::as_str).unwrap_or("");
    if orig_ev == "unverified" && EVIDENCE_REQUIRING_REF.contains(&rel_ev) {
        let new_ref = relayed_claim.get("evidence_ref").and_then(Value::as_str).unwrap_or("").trim();
        let old_ref = orig_claim.get("evidence_ref").and_then(Value::as_str).unwrap_or("").trim();
        if new_ref.is_empty() {
            errors.push(format!(
                "ERR_UNVERIFIED_EVIDENCE_UPGRADE: cannot upgrade evidence from 'unverified' to {rel_ev:?} without a new evidence_ref"
            ));
        } else if !old_ref.is_empty() && new_ref == old_ref {
            errors.push(format!(
                "ERR_UNVERIFIED_EVIDENCE_UPGRADE: evidence_ref {new_ref:?} must be new when upgrading from 'unverified' to {rel_ev:?}"
            ));
        }
    }

    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

pub fn is_promotion_error(errors: &[String]) -> bool {
    errors.iter().any(|e| e.contains("ERR_UNAUTHORIZED_PROMOTION"))
}

pub fn validate_handoff(handoff: &Value) -> Result<(), Vec<String>> {
    let Some(obj) = handoff.as_object() else {
        return Err(vec!["handoff must be a JSON object".to_string()]);
    };
    let mut errors = Vec::new();
    let schema = obj.get("schema").and_then(Value::as_str);
    if schema != Some(HANDOFF_SCHEMA) {
        errors.push(format!("handoff.schema must be {HANDOFF_SCHEMA:?}, got {schema:?}"));
    }
    if !is_nonempty_str(obj.get("letter")) {
        errors.push("handoff.letter must be a concise non-empty natural string".to_string());
    }
    let Some(card) = obj.get("card").and_then(Value::as_object) else {
        errors.push("handoff.card must be a JSON object".to_string());
        return Err(errors);
    };
    match card.get("project_rev") {
        None | Some(Value::Null) | Some(Value::Bool(_)) => errors.push("handoff.card.project_rev is required".to_string()),
        Some(Value::String(s)) if s.trim().is_empty() => errors.push("handoff.card.project_rev is required".to_string()),
        _ => {}
    }
    if !is_nonempty_str(card.get("scope_id")) {
        errors.push("handoff.card.scope_id must be a non-empty string".to_string());
    }
    if !matches!(card.get("artifact_refs"), Some(Value::Array(_))) {
        errors.push("handoff.card.artifact_refs must be a list".to_string());
    }
    match card.get("claims").and_then(Value::as_array) {
        Some(claims) => {
            for (i, claim) in claims.iter().enumerate() {
                if let Err(errs) = validate_claim(claim) {
                    errors.extend(errs.into_iter().map(|e| format!("handoff.card.claims[{i}]: {e}")));
                }
            }
        }
        None => errors.push("handoff.card.claims must be a list".to_string()),
    }
    if !matches!(card.get("hard_bounds"), Some(Value::Array(_))) {
        errors.push("handoff.card.hard_bounds must be a list".to_string());
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

pub fn validate_receipt(receipt: &Value) -> Result<(), Vec<String>> {
    let Some(obj) = receipt.as_object() else {
        return Err(vec!["receipt must be a JSON object".to_string()]);
    };
    let mut errors = Vec::new();
    let schema = obj.get("schema").and_then(Value::as_str);
    if schema != Some(RECEIPT_SCHEMA) {
        errors.push(format!("receipt.schema must be {RECEIPT_SCHEMA:?}, got {schema:?}"));
    }
    let Some(status) = obj.get("status").and_then(Value::as_str).filter(|s| RECEIPT_STATUSES.contains(s)) else {
        let got = obj.get("status");
        errors.push(format!("receipt.status must be one of {RECEIPT_STATUSES:?}, got {got:?}"));
        return Err(errors);
    };
    if !is_nonempty_str(obj.get("summary")) {
        errors.push("receipt.summary must be a non-empty string".to_string());
    }
    match status {
        "done_my_part" => {
            if !is_nonempty_str(obj.get("artifact_ref")) {
                errors.push("done_my_part receipt requires a non-empty artifact_ref".to_string());
            }
        }
        "needs_decision" => {
            match obj.get("question").and_then(Value::as_object) {
                Some(q) => {
                    for field in ["text", "target_hint", "conflict_ref"] {
                        if !is_nonempty_str(q.get(field)) {
                            errors.push(format!("needs_decision receipt.question.{field} must be a non-empty string"));
                        }
                    }
                }
                None => errors.push("needs_decision receipt requires question object {text, target_hint, conflict_ref}".to_string()),
            }
            check_optional_nonempty(obj, "draft_ref", "needs_decision receipt", &mut errors);
        }
        "unverified_handoff" => {
            if !is_nonempty_str(obj.get("artifact_ref")) {
                errors.push("unverified_handoff receipt requires a non-empty artifact_ref".to_string());
            }
            match obj.get("unverified_items").and_then(Value::as_array) {
                Some(items) if !items.is_empty() => {
                    for (i, it) in items.iter().enumerate() {
                        if !(is_nonempty_str(Some(it)) || it.is_object()) {
                            errors.push(format!("receipt.unverified_items[{i}] must be a non-empty string or object"));
                        }
                    }
                }
                _ => errors.push("unverified_handoff receipt requires a non-empty unverified_items list".to_string()),
            }
        }
        _ => {}
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
