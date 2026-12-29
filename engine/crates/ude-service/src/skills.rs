//! Skill index loading, deterministic routing, and PM validation.
//!
//! The runtime deliberately keeps skill bodies out of the resident index. The
//! index is a routing graph; `SKILL.md` / `recipe.yaml` are read on demand.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ude_core::{Result, UdeError};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkillIndexEntry {
    pub id: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub thesis: String,
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default, rename = "whenNot", alias = "when_not")]
    pub when_not: Vec<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub logic: Vec<String>,
    #[serde(default)]
    pub always: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub executable: bool,
    #[serde(default, rename = "tokenEstimate")]
    pub token_estimate: u32,
    #[serde(default, alias = "conflict")]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default)]
    pub enhances: Vec<String>,
    #[serde(default, alias = "blockTypes")]
    pub block_types: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_stage")]
    pub stage: Vec<String>,
    #[serde(default, alias = "schemaVersion")]
    pub schema_version: u32,
    #[serde(default)]
    pub code: String,
    #[serde(default, alias = "codeLabel")]
    pub code_label: String,
    #[serde(default, alias = "nameZh")]
    pub name_zh: String,
    #[serde(default, alias = "softTensions")]
    pub soft_tensions: Vec<String>,
    #[serde(default)]
    pub alternatives: Vec<String>,
}

fn deserialize_stage<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where D: serde::Deserializer<'de> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StageValue { One(String), Many(Vec<String>) }
    Ok(match Option::<StageValue>::deserialize(deserializer)? {
        Some(StageValue::One(value)) => vec![value],
        Some(StageValue::Many(values)) => values,
        None => Vec::new(),
    })
}

impl SkillIndexEntry {
    pub fn is_published(&self) -> bool { self.status.eq_ignore_ascii_case("published") }
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|value| value.eq_ignore_ascii_case(tag))
    }
    pub fn excluded_by(&self) -> impl Iterator<Item = &String> {
        self.excludes.iter().chain(self.conflicts.iter())
    }
    pub fn public_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "layer": self.layer, "category": self.category,
            "name": self.name, "version": self.version, "status": self.status,
            "path": self.path, "summary": self.summary, "thesis": self.thesis,
            "when": self.when, "whenNot": self.when_not, "requires": self.requires,
            "logic": self.logic, "always": self.always, "tags": self.tags,
            "executable": self.executable, "tokenEstimate": self.token_estimate,
            "conflicts": self.conflicts, "excludes": self.excludes,
            "enhances": self.enhances, "blockTypes": self.block_types, "stage": self.stage,
            "schemaVersion": self.schema_version, "code": self.code, "codeLabel": self.code_label,
            "nameZh": self.name_zh, "softTensions": self.soft_tensions, "alternatives": self.alternatives,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexFile {
    #[serde(default)]
    skills: Vec<SkillIndexEntry>,
}

#[derive(Debug, Clone)]
pub struct SkillIndex {
    pub root: PathBuf,
    pub entries: Vec<SkillIndexEntry>,
}

impl SkillIndex {
    pub fn entry(&self, id: &str) -> Option<&SkillIndexEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
    fn map(&self) -> HashMap<&str, &SkillIndexEntry> {
        self.entries.iter().map(|entry| (entry.id.as_str(), entry)).collect()
    }
}

/// Resolve `knowledge/` from an explicit path, `UDE_KNOWLEDGE_DIR`, or by
/// walking up from the current directory until `knowledge/index.json` exists.
pub fn resolve_knowledge_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        if path.join("index.json").is_file() { return Ok(path.to_path_buf()); }
        return Err(UdeError::InvalidDocument(format!(
            "knowledge root has no index.json: {}", path.display()
        )));
    }
    if let Ok(value) = std::env::var("UDE_KNOWLEDGE_DIR") {
        let path = PathBuf::from(value);
        if path.join("index.json").is_file() { return Ok(path); }
    }
    let cwd = std::env::current_dir()
        .map_err(|error| UdeError::InvalidDocument(format!("cwd unavailable: {error}")))?;
    for ancestor in cwd.ancestors() {
        let candidate = ancestor.join("knowledge");
        if candidate.join("index.json").is_file() { return Ok(candidate); }
    }
    Err(UdeError::InvalidDocument(
        "knowledge/index.json not found; set UDE_KNOWLEDGE_DIR".to_string(),
    ))
}

pub fn load_index(explicit_root: Option<&Path>) -> Result<SkillIndex> {
    let root = resolve_knowledge_root(explicit_root)?;
    let text = std::fs::read_to_string(root.join("index.json"))?;
    let mut entries: Vec<SkillIndexEntry> = serde_json::from_str::<IndexFile>(&text)
        .map(|file| file.skills)
        .or_else(|_| serde_json::from_str::<Vec<SkillIndexEntry>>(&text))?;
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(SkillIndex { root, entries })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillContent {
    pub entry: SkillIndexEntry,
    pub skill_md: String,
    pub recipe_yaml: Option<String>,
    pub files: Vec<String>,
}

fn skill_directory(index: &SkillIndex, id: &str) -> Result<(PathBuf, PathBuf)> {
    let entry = index.entry(id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown skill: {id}")))?;
    let root = index.root.canonicalize()
        .map_err(|error| UdeError::InvalidDocument(format!("knowledge root: {error}")))?;
    let directory = root.join(&entry.path).canonicalize()
        .map_err(|error| UdeError::PathEscape(format!("skill path {}: {error}", entry.path)))?;
    if !directory.starts_with(&root) {
        return Err(UdeError::PathEscape(format!("skill path escapes knowledge root: {}", entry.path)));
    }
    Ok((root, directory))
}

fn list_subfiles(directory: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for folder in ["cards", "examples"] {
        let base = directory.join(folder);
        if !base.is_dir() { continue; }
        let mut stack = vec![base];
        while let Some(current) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&current) else { continue; };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() { stack.push(path); continue; }
                if !path.is_file() { continue; }
                if let Ok(relative) = path.strip_prefix(directory) {
                    files.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    files.sort();
    files
}

/// Read one skill body on demand, rejecting path escape.
pub fn read_skill(index: &SkillIndex, id: &str) -> Result<SkillContent> {
    let entry = index.entry(id)
        .ok_or_else(|| UdeError::InvalidDocument(format!("unknown skill: {id}")))?
        .clone();
    let (_root, directory) = skill_directory(index, id)?;
    let skill_md = std::fs::read_to_string(directory.join("SKILL.md"))
        .map_err(|error| UdeError::InvalidDocument(format!("skill {id} SKILL.md: {error}")))?;
    let recipe = directory.join("recipe.yaml");
    let recipe_yaml = if recipe.is_file() { Some(std::fs::read_to_string(recipe)?) } else { None };
    Ok(SkillContent { entry, skill_md, recipe_yaml, files: list_subfiles(&directory) })
}

fn slice_section(text: &str, section: &str) -> Option<String> {
    let wanted = section.trim().trim_start_matches('#').trim();
    let lines: Vec<&str> = text.lines().collect();
    let mut level = 0usize;
    let mut start = None;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
        if hashes == 0 || !trimmed[hashes..].starts_with(' ') { continue; }
        let title = trimmed[hashes..].trim();
        if start.is_none() && title == wanted { start = Some(index); level = hashes; }
        else if let Some(start) = start && index > start && hashes <= level {
            return Some(lines[start..index].join("\n"));
        }
    }
    start.map(|start| lines[start..].join("\n"))
}

/// Read one sub-file and/or a heading slice from it.
pub fn read_skill_file(index: &SkillIndex, id: &str, file: &str, section: Option<&str>) -> Result<String> {
    if file.is_empty() || file.contains('\0') || file.contains(':') || file.starts_with('/') || file.starts_with('\\') {
        return Err(UdeError::PathEscape(format!("invalid skill file path: {file}")));
    }
    if file.split(['/', '\\']).any(|part| part == "..") {
        return Err(UdeError::PathEscape(format!("skill file path escapes package: {file}")));
    }
    let (_root, directory) = skill_directory(index, id)?;
    let resolved = directory.join(file).canonicalize()
        .map_err(|error| UdeError::PathEscape(format!("skill file {file}: {error}")))?;
    if !resolved.starts_with(&directory) {
        return Err(UdeError::PathEscape(format!("skill file escapes package: {file}")));
    }
    let text = std::fs::read_to_string(&resolved)?;
    Ok(match section { Some(section) => slice_section(&text, section).ok_or_else(|| UdeError::InvalidDocument(format!("section not found: {section}")))?, None => text })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSearchRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub include_drafts: bool,
}

pub fn search(index: &SkillIndex, request: &SkillSearchRequest) -> Vec<SkillIndexEntry> {
    let query = request.query.to_ascii_lowercase();
    index.entries.iter().filter(|entry| {
        if !request.include_drafts && !entry.is_published() { return false; }
        if request.layer.as_deref().is_some_and(|layer| !entry.layer.eq_ignore_ascii_case(layer)) { return false; }
        if request.category.as_deref().is_some_and(|category| !entry.category.eq_ignore_ascii_case(category)) { return false; }
        if request.tag.as_deref().is_some_and(|tag| !entry.has_tag(tag)) { return false; }
        if query.is_empty() { return true; }
        entry.id.to_ascii_lowercase().contains(&query)
            || entry.name.to_ascii_lowercase().contains(&query)
            || entry.summary.to_ascii_lowercase().contains(&query)
            || entry.tags.iter().any(|tag| tag.to_ascii_lowercase().contains(&query))
    }).cloned().collect()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Budget {
    pub base: usize,
    pub enhance: usize,
}

impl Budget {
    pub fn total(self) -> usize { self.base + self.enhance }
}

pub fn budget_for(block_type: Option<&str>) -> Budget {
    match block_type {
        Some("hero-title") => Budget { base: 2, enhance: 1 },
        Some("body-text") | Some("background") => Budget { base: 2, enhance: 0 },
        Some("decor") => Budget { base: 1, enhance: 0 },
        _ => Budget { base: 2, enhance: 1 },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignRequest {
    pub role: String,
    #[serde(default)]
    pub block_type: Option<String>,
    #[serde(default)]
    pub required_tags: Vec<String>,
    #[serde(default)]
    pub required_ids: Vec<String>,
    #[serde(default)]
    pub enhance_tags: Vec<String>,
    #[serde(default)]
    pub excluded_tags: Vec<String>,
    #[serde(default)]
    pub excluded_ids: Vec<String>,
    #[serde(default)]
    pub budget_override: Option<Budget>,
    #[serde(default)]
    pub include_drafts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignResult {
    pub required: Vec<String>,
    pub enhanced: Vec<String>,
    pub removed: Vec<String>,
    pub budget: Budget,
    pub total_tokens: u32,
    pub conflicts: Vec<String>,
    pub needs_reassign: bool,
}

fn role_allows(role: &str, entry: &SkillIndexEntry, block_type: Option<&str>) -> bool {
    match role.trim().to_ascii_lowercase().as_str() {
        "pm" => entry.layer == "logic",
        "design-lead" | "lead" => matches!(entry.layer.as_str(), "style" | "profile" | "logic"),
        "specialist" => entry.layer == "specialty",
        "block-designer" | "designer" => {
            if !matches!(entry.layer.as_str(), "technique" | "style") { return false; }
            match block_type {
                Some(block) => entry.block_types.is_empty() || entry.block_types.iter().any(|value| value == block),
                None => true,
            }
        }
        "block-executor" | "executor" => entry.executable || entry.tags.iter().any(|tag| matches!(tag.as_str(), "tool" | "process" | "automation")),
        "reviewer" => matches!(entry.layer.as_str(), "logic" | "profile"),
        _ => true,
    }
}

fn user_excluded(entry: &SkillIndexEntry, request: &AssignRequest) -> bool {
    request.excluded_ids.iter().any(|id| id == &entry.id)
        || request.excluded_tags.iter().any(|tag| entry.has_tag(tag))
}

fn closure(required: &mut BTreeSet<String>, map: &HashMap<&str, &SkillIndexEntry>) {
    let mut queue: VecDeque<String> = required.iter().cloned().collect();
    while let Some(id) = queue.pop_front() {
        let Some(entry) = map.get(id.as_str()) else { continue; };
        for dependency in &entry.requires {
            if required.insert(dependency.clone()) {
                queue.push_back(dependency.clone());
            }
        }
    }
}

pub fn assign_skills(index: &SkillIndex, request: &AssignRequest) -> AssignResult {
    let map = index.map();
    let budget = request.budget_override.unwrap_or_else(|| budget_for(request.block_type.as_deref()));
    let mut required = BTreeSet::new();
    let mut conflicts = Vec::new();
    let mut removed = Vec::new();

    for id in &request.required_ids {
        if let Some(entry) = map.get(id.as_str()) {
            if !role_allows(&request.role, entry, request.block_type.as_deref()) {
                conflicts.push(format!("{id}: role {} does not allow layer {}", request.role, entry.layer));
            } else if user_excluded(entry, request) {
                conflicts.push(format!("{id}: excluded by request"));
            } else {
                required.insert(id.clone());
            }
        } else {
            conflicts.push(format!("{id}: unknown skill"));
        }
    }
    if !request.required_tags.is_empty() {
        for entry in &index.entries {
            if (!request.include_drafts && !entry.is_published()) || !role_allows(&request.role, entry, request.block_type.as_deref()) { continue; }
            if user_excluded(entry, request) { continue; }
            if request.required_tags.iter().any(|tag| entry.has_tag(tag)) {
                required.insert(entry.id.clone());
            }
        }
    }
    closure(&mut required, &map);

    let required_ids: HashSet<&str> = required.iter().map(String::as_str).collect();
    for id in &required {
        let Some(entry) = map.get(id.as_str()) else { continue; };
        for blocked in entry.excluded_by() {
            if required_ids.contains(blocked.as_str()) {
                conflicts.push(format!("{id} excludes required {blocked}"));
            }
        }
    }
    for id in &required {
        if let Some(entry) = map.get(id.as_str()) {
            if user_excluded(entry, request) {
                conflicts.push(format!("{id}: excluded by request"));
            }
        }
    }

    let mut candidates: Vec<&SkillIndexEntry> = index.entries.iter()
        .filter(|entry| request.include_drafts || entry.is_published())
        .filter(|entry| role_allows(&request.role, entry, request.block_type.as_deref()))
        .filter(|entry| !required.contains(&entry.id))
        .filter(|entry| !user_excluded(entry, request))
        .collect();
    let enhances: HashSet<&str> = required.iter()
        .filter_map(|id| map.get(id.as_str()))
        .flat_map(|entry| entry.enhances.iter().map(String::as_str))
        .collect();
    candidates.sort_by_key(|entry| {
        let priority = if request.enhance_tags.iter().any(|tag| entry.has_tag(tag)) { 0 }
            else if enhances.contains(entry.id.as_str()) { 1 }
            else { 2 };
        (priority, entry.id.clone())
    });
    let mut enhanced = Vec::new();
    let capacity = budget.total().saturating_sub(required.len());
    for entry in candidates {
        if enhanced.len() >= capacity { break; }
        if required.iter().any(|id| map.get(id.as_str()).is_some_and(|selected| selected.excluded_by().any(|blocked| blocked == &entry.id))) {
            continue;
        }
        enhanced.push(entry.id.clone());
    }
    let removed_ids: Vec<String> = index.entries.iter()
        .filter(|entry| user_excluded(entry, request)).map(|entry| entry.id.clone()).collect();
    removed.extend(removed_ids);
    let selected: Vec<&SkillIndexEntry> = required.iter().chain(enhanced.iter())
        .filter_map(|id| map.get(id.as_str()).copied()).collect();
    let total_tokens = selected.iter().map(|entry| entry.token_estimate).sum();
    let needs_reassign = required.len() > budget.total();
    AssignResult {
        required: required.into_iter().collect(),
        enhanced,
        removed,
        budget,
        total_tokens,
        conflicts,
        needs_reassign,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateRequest {
    pub role: String,
    #[serde(default)]
    pub block_type: Option<String>,
    #[serde(default)]
    pub required_ids: Vec<String>,
    #[serde(default)]
    pub required_tags: Vec<String>,
    #[serde(default)]
    pub assigned: Vec<String>,
    #[serde(default)]
    pub enhance_tags: Vec<String>,
    #[serde(default)]
    pub excluded_tags: Vec<String>,
    #[serde(default)]
    pub excluded_ids: Vec<String>,
    #[serde(default)]
    pub budget_override: Option<Budget>,
    #[serde(default)]
    pub include_drafts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateChange {
    pub action: String,
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateResult {
    pub corrected_assignment: Vec<String>,
    pub changes: Vec<ValidateChange>,
    pub needs_reassign: bool,
    pub budget: Budget,
}

pub fn validate_assignment(index: &SkillIndex, request: &ValidateRequest) -> ValidateResult {
    let map = index.map();
    let budget = request.budget_override.unwrap_or_else(|| budget_for(request.block_type.as_deref()));
    let required_request = AssignRequest {
        role: request.role.clone(),
        block_type: request.block_type.clone(),
        required_tags: request.required_tags.clone(),
        required_ids: request.required_ids.clone(),
        enhance_tags: request.enhance_tags.clone(),
        excluded_tags: request.excluded_tags.clone(),
        excluded_ids: request.excluded_ids.clone(),
        budget_override: Some(budget),
        include_drafts: request.include_drafts,
    };
    let required_result = assign_skills(index, &required_request);
    let required: BTreeSet<String> = required_result.required.into_iter().collect();
    let mut assignment: Vec<String> = request.assigned.iter()
        .filter(|id| map.contains_key(id.as_str())).cloned().collect();
    let mut changes = Vec::new();

    // 1. exclusion
    let snapshot = assignment.clone();
    assignment.retain(|id| {
        let Some(entry) = map.get(id.as_str()) else { return false; };
        let request_excluded = request.excluded_ids.iter().any(|value| value == id)
            || request.excluded_tags.iter().any(|tag| entry.has_tag(tag));
        let graph_excluded = snapshot.iter().any(|other| {
            other != id
                && map.get(other.as_str()).is_some_and(|other_entry| other_entry.excluded_by().any(|blocked| blocked == id))
        });
        if request_excluded || graph_excluded {
            changes.push(ValidateChange { action: "removed".into(), id: id.clone(),
                reason: if request_excluded { "brief exclusion" } else { "routing conflict" }.into() });
            false
        } else { true }
    });

    // 2. completion (required + requires closure)
    for id in required.iter() {
        if !assignment.contains(id) {
            assignment.push(id.clone());
            changes.push(ValidateChange { action: "added".into(), id: id.clone(), reason: "required/completion".into() });
        }
    }

    // 3. yield: only enhanced items yield; required over budget reassigns.
    let total = budget.total();
    if required.len() > total {
        return ValidateResult {
            corrected_assignment: assignment,
            changes,
            needs_reassign: true,
            budget,
        };
    }
    while assignment.len() > total {
        let Some(index) = assignment.iter().rposition(|id| !required.contains(id)) else { break; };
        let id = assignment.remove(index);
        changes.push(ValidateChange { action: "removed".into(), id, reason: "budget yield".into() });
    }
    ValidateResult { corrected_assignment: assignment, changes, needs_reassign: false, budget }
}

pub fn index_json(index: &SkillIndex, request: &SkillSearchRequest) -> serde_json::Value {
    serde_json::json!({
        "root": index.root.display().to_string(),
        "skills": search(index, request).iter().map(SkillIndexEntry::public_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, layer: &str) -> SkillIndexEntry {
        SkillIndexEntry { id: id.into(), layer: layer.into(), status: "published".into(), ..Default::default() }
    }
    fn index(entries: Vec<SkillIndexEntry>) -> SkillIndex {
        SkillIndex { root: PathBuf::from("."), entries }
    }
    fn req() -> AssignRequest {
        AssignRequest { role: "pm".into(), block_type: Some("hero-title".into()), required_tags: vec![], required_ids: vec![], enhance_tags: vec![], excluded_tags: vec![], excluded_ids: vec![], budget_override: None, include_drafts: false }
    }

    #[test]
    fn subfiles_and_section_slices_are_bounded() {
        let root = std::env::temp_dir().join(format!("ude-skill-files-{}", std::process::id()));
        let package = root.join("skills/logic/demo");
        std::fs::create_dir_all(package.join("cards")).unwrap();
        std::fs::create_dir_all(package.join("examples")).unwrap();
        std::fs::write(package.join("SKILL.md"), "# Demo\n\n## A1\nbody\n\n## A2\nmore").unwrap();
        std::fs::write(package.join("cards/a1.md"), "## A1\ncard body\n\n## A2\ntail").unwrap();
        std::fs::write(package.join("examples/demo.html"), "<p>demo</p>").unwrap();
        let index = SkillIndex { root: root.clone(), entries: vec![SkillIndexEntry { id: "demo".into(), path: "skills/logic/demo".into(), ..Default::default() }] };
        let content = read_skill(&index, "demo").unwrap();
        assert!(content.files.contains(&"cards/a1.md".to_string()));
        assert!(content.files.contains(&"examples/demo.html".to_string()));
        let section = read_skill_file(&index, "demo", "cards/a1.md", Some("A1")).unwrap();
        assert!(section.contains("card body"));
        assert!(!section.contains("tail"));
        assert!(read_skill_file(&index, "demo", "../escape.md", None).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn loads_real_index_and_skill_body() {
        let index = load_index(None).expect("knowledge index");
        assert!(index.entry("plan-before-mutate").is_some());
        let content = read_skill(&index, "plan-before-mutate").expect("skill");
        assert!(!content.skill_md.is_empty());
    }

    #[test]
    fn requires_closure_and_conflicts_are_deterministic() {
        let mut a = entry("a", "logic"); a.requires = vec!["b".into()];
        let mut b = entry("b", "logic"); b.requires = vec!["c".into()]; b.excludes = vec!["x".into()];
        let c = entry("c", "logic");
        let x = entry("x", "logic");
        let mut r = req(); r.required_ids = vec!["a".into()];
        let result = assign_skills(&index(vec![a, b, c, x]), &r);
        assert_eq!(result.required, vec!["a", "b", "c"]);
        assert!(result.conflicts.is_empty());
        assert!(!result.needs_reassign);
    }

    #[test]
    fn enhances_fill_remaining_budget_and_required_overflow_flags() {
        let a = entry("a", "logic");
        let mut b = entry("b", "logic"); b.enhances = vec!["c".into()];
        let c = entry("c", "logic");
        let mut r = req(); r.required_ids = vec!["a".into()]; r.enhance_tags = vec!["preferred".into()];
        r.budget_override = Some(Budget { base: 1, enhance: 1 });
        let mut index = index(vec![a, b, c]);
        index.entries[1].tags.push("preferred".into());
        let result = assign_skills(&index, &r);
        assert_eq!(result.enhanced, vec!["b"]);
        assert!(result.required.len() <= result.budget.total());
        let mut r = req(); r.required_ids = vec!["a".into(), "b".into(), "c".into()]; r.budget_override = Some(Budget { base: 1, enhance: 0 });
        let result = assign_skills(&index, &r);
        assert!(result.needs_reassign);
    }

    #[test]
    fn pm_validate_excludes_completes_then_yields() {
        let mut a = entry("a", "logic"); a.requires = vec!["b".into()];
        let b = entry("b", "logic");
        let mut c = entry("c", "logic"); c.excludes = vec!["d".into()];
        let d = entry("d", "logic");
        let index = index(vec![a, b, c, d]);
        let request = ValidateRequest {
            role: "pm".into(), block_type: Some("hero-title".into()),
            required_ids: vec!["a".into()], required_tags: vec![],
            assigned: vec!["c".into(), "d".into()], enhance_tags: vec![],
            excluded_tags: vec![], excluded_ids: vec![], budget_override: Some(Budget { base: 2, enhance: 0 }), include_drafts: false,
        };
        let result = validate_assignment(&index, &request);
        assert_eq!(result.corrected_assignment, vec!["a", "b"]);
        assert!(result.changes.iter().any(|change| change.action == "removed" && change.id == "d"));
        assert!(result.changes.iter().any(|change| change.action == "added" && change.id == "b"));
        assert!(!result.needs_reassign);
    }

    #[test]
    fn role_allows_isolates_specialist_and_design_lead() {
        let logic = entry("s-logic", "logic");
        let style = entry("s-style", "style");
        let profile = entry("s-profile", "profile");
        let technique = entry("s-tech", "technique");
        let specialty = entry("s-spec", "specialty");
        let mut exec = entry("s-exec", "technique");
        exec.tags.push("automation".into());

        // specialist gets ONLY specialty layer
        assert!(role_allows("specialist", &specialty, None));
        assert!(!role_allows("specialist", &logic, None));
        assert!(!role_allows("specialist", &style, None));
        assert!(!role_allows("specialist", &profile, None));
        assert!(!role_allows("specialist", &technique, None));

        // design-lead / lead never get technique or specialty
        for r in ["design-lead", "lead"] {
            assert!(role_allows(r, &style, None));
            assert!(role_allows(r, &profile, None));
            assert!(role_allows(r, &logic, None));
            assert!(!role_allows(r, &technique, None));
            assert!(!role_allows(r, &specialty, None));
        }

        // aliases
        assert!(role_allows("designer", &technique, Some("hero-title")));
        assert!(!role_allows("designer", &logic, None));
        assert!(role_allows("block-executor", &exec, None));
        assert!(!role_allows("block-executor", &logic, None));
        assert!(role_allows("reviewer", &logic, None));
        assert!(role_allows("reviewer", &profile, None));
        assert!(!role_allows("reviewer", &technique, None));
    }
}
