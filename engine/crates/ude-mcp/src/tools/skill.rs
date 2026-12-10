//! Skill index, on-demand body read, deterministic assignment and PM validation.

use crate::EngineService;
use serde_json::{Value, json};
use ude_core::{Result, UdeError};
use ude_service::skills::{
    AssignRequest, SkillSearchRequest, ValidateRequest, assign_skills, index_json, load_index,
    read_skill, read_skill_file, validate_assignment,
};

fn parse<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T> {
    serde_json::from_value(args.clone())
        .map_err(|error| UdeError::InvalidDocument(format!("invalid skill request: {error}")))
}

pub(crate) fn tool_skill_search(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let index = load_index(None)?;
    let request = parse::<SkillSearchRequest>(args)?;
    Ok(crate::text_result(index_json(&index, &request)))
}

pub(crate) fn tool_skill_read(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let index = load_index(None)?;
    let id = args.get("id").and_then(Value::as_str)
        .ok_or_else(|| UdeError::InvalidDocument("skill_read needs id".to_string()))?;
    if let Some(file) = args.get("file").and_then(Value::as_str) {
        let section = args.get("section").and_then(Value::as_str);
        let text = read_skill_file(&index, id, file, section)?;
        return Ok(crate::text_result(json!({
            "ok": true, "id": id, "file": file, "section": section, "content": text
        })));
    }
    let content = read_skill(&index, id)?;
    Ok(crate::text_result(json!({
        "ok": true,
        "entry": content.entry,
        "skillMd": content.skill_md,
        "recipeYaml": content.recipe_yaml,
        "files": content.files,
    })))
}

pub(crate) fn tool_skill_assign(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let index = load_index(None)?;
    let request = parse::<AssignRequest>(args)?;
    let result = assign_skills(&index, &request);
    Ok(crate::text_result(json!({ "ok": true, "assignment": result })))
}

pub(crate) fn tool_skill_validate(_session: &mut EngineService, args: &Value) -> Result<Value> {
    let index = load_index(None)?;
    let request = parse::<ValidateRequest>(args)?;
    let result = validate_assignment(&index, &request);
    Ok(crate::text_result(json!({ "ok": true, "validation": result })))
}
