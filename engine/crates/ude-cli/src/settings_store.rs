//! Control Plane settings SSOT backed by `<workspace>/cache/ude-settings.json`
//! and mirrored `<workspace>/cache/recording-policy.json`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

pub const SCHEMA_VERSION: u64 = 2;

const DESIGN_MODES: &[&str] = &["simple", "pro", "free"];
const BLOCK_STRATEGIES: &[&str] = &["single", "pool", "split"];
const SUPERVISION_MODES: &[&str] = &["auto", "confirm_lead", "confirm_final"];
const GPU_MODES: &[&str] = &["auto", "discrete", "integrated"];
const RT_MODES: &[&str] = &["off", "engine", "vulkan"];
const CANVAS_PRESETS: &[&str] = &["1080p", "4k"];
const RECORDING_CODECS: &[&str] = &["h264", "h265", "vp9", "prores"];
const HARNESS_KINDS: &[&str] = &["host", "dsh", "codex", "agy", "agy-conv", "claude", "custom"];

pub struct SettingsStore {
    settings_path: PathBuf,
    recording_policy_path: PathBuf,
    data: Value,
}

pub fn default_settings(port: u16) -> Value {
    json!({
        "schemaVersion": SCHEMA_VERSION,
        "revision": 1,
        "source": "control-plane",
        "workspace": "",
        "output": "",
        "cache": "",
        "ffmpeg": "",
        "vulkanDll": "",
        "designMode": "pro",
        "planLock": true,
        "blockStrategy": "split",
        "blockWorkers": 3,
        "blockMaxDepth": 3,
        "blockMaxWidth": 5,
        "maxLayersPerBlock": 65,
        "supervisionMode": "auto",
        "roleRoutes": {
            "lead": "dsh",
            "specialist": "dsh",
            "blockDesigner": "dsh",
            "blockExecutor": "dsh",
            "reviewer": "dsh",
            "pm": "host"
        },
        "concurrency": {
            "maxParallelWorkers": 3,
            "defaultTimeoutSec": 300,
            "autoSpawnOnDispatch": false,
            "autoWakePm": true
        },
        "agentProfiles": {
            "facet": { "harness": "dsh", "model": "", "preset": "ude-facet", "extraArgs": [], "enabled": false },
            "pm": { "harness": "host", "model": "", "preset": "ude-pm", "extraArgs": [], "enabled": true },
            "specialistCopy": { "harness": "dsh", "model": "", "preset": "ude-specialist", "extraArgs": [], "enabled": true },
            "specialistVideo": { "harness": "dsh", "model": "", "preset": "ude-specialist", "extraArgs": [], "enabled": false },
            "specialistAudio": { "harness": "dsh", "model": "", "preset": "ude-specialist", "extraArgs": [], "enabled": false },
            "specialistWeb": { "harness": "dsh", "model": "", "preset": "ude-specialist", "extraArgs": [], "enabled": false },
            "lead": { "harness": "dsh", "model": "", "preset": "ude-lead", "extraArgs": [], "enabled": true },
            "blockDesigner": { "harness": "dsh", "model": "", "preset": "ude-block-designer", "extraArgs": [], "enabled": true },
            "blockExecutor": { "harness": "dsh", "model": "", "preset": "ude-block-executor", "extraArgs": [], "enabled": true },
            "reviewer": { "harness": "dsh", "model": "", "preset": "ude-reviewer", "extraArgs": [], "enabled": true },
            "fontReview": { "harness": "dsh", "model": "", "preset": "font-review", "extraArgs": [], "enabled": false }
        },
        "harnessBinaries": {
            "dsh": { "cmd": "", "profile": "headless", "patchFile": "" },
            "codex": { "cmd": "", "sandbox": "workspace-write" },
            "agy": { "cmd": "", "mode": "cli" },
            "claude": { "cmd": "" },
            "custom": { "cmd": "", "argsTemplate": [] }
        },
        "canvasPreset": "1080p",
        "cpuCores": 8,
        "gpuMode": "auto",
        "gpuMemoryMb": 4096,
        "rtMode": "off",
        "rtIntensity": 0.5,
        "spp": 16,
        "recording": {
            "source": "desktop",
            "audio": "none",
            "codec": "h264",
            "bitrateKbps": 12000,
            "output": "output/recordings",
            "aiAllowed": false
        },
        "assetRoots": [],
        "imageProvider": "",
        "videoProvider": "",
        "controlPlane": {
            "host": "127.0.0.1",
            "port": port
        },
        "updatedAt": 0
    })
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn deep_merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                match t.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        deep_merge(existing, v);
                    }
                    _ => {
                        t.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (t, p) => *t = p.clone(),
    }
}

fn err_400(code: &str, message: impl Into<String>) -> (u16, Value) {
    (400, json!({ "ok": false, "error": code, "message": message.into() }))
}

fn check_enum(obj: &Map<String, Value>, key: &str, allowed: &[&str]) -> Result<(), (u16, Value)> {
    if let Some(val) = obj.get(key) {
        let Some(s) = val.as_str() else {
            return Err(err_400("ERR_INVALID_SETTINGS", format!("{key} must be a string")));
        };
        if !allowed.contains(&s) {
            return Err(err_400(
                "ERR_INVALID_SETTINGS",
                format!("{key} must be one of {allowed:?}, got {s:?}"),
            ));
        }
    }
    Ok(())
}

fn check_int_range(obj: &Map<String, Value>, key: &str, min: i64, max: i64) -> Result<(), (u16, Value)> {
    if let Some(val) = obj.get(key) {
        let Some(n) = val.as_i64() else {
            return Err(err_400("ERR_INVALID_SETTINGS", format!("{key} must be an integer")));
        };
        if n < min || n > max {
            return Err(err_400(
                "ERR_INVALID_SETTINGS",
                format!("{key} must be in {min}..={max}, got {n}"),
            ));
        }
    }
    Ok(())
}

fn check_float_range(obj: &Map<String, Value>, key: &str, min: f64, max: f64) -> Result<(), (u16, Value)> {
    if let Some(val) = obj.get(key) {
        let Some(n) = val.as_f64() else {
            return Err(err_400("ERR_INVALID_SETTINGS", format!("{key} must be a number")));
        };
        if !n.is_finite() || n < min || n > max {
            return Err(err_400(
                "ERR_INVALID_SETTINGS",
                format!("{key} must be in {min}..={max}, got {n}"),
            ));
        }
    }
    Ok(())
}

fn validate_patch(patch: &Map<String, Value>) -> Result<(), (u16, Value)> {
    check_enum(patch, "designMode", DESIGN_MODES)?;
    check_enum(patch, "blockStrategy", BLOCK_STRATEGIES)?;
    check_enum(patch, "supervisionMode", SUPERVISION_MODES)?;
    check_enum(patch, "gpuMode", GPU_MODES)?;
    check_enum(patch, "rtMode", RT_MODES)?;
    check_enum(patch, "canvasPreset", CANVAS_PRESETS)?;

    check_int_range(patch, "blockWorkers", 2, 6)?;
    check_int_range(patch, "blockMaxDepth", 1, 5)?;
    check_int_range(patch, "blockMaxWidth", 2, 8)?;
    check_int_range(patch, "maxLayersPerBlock", 10, 200)?;
    check_int_range(patch, "cpuCores", 1, 64)?;
    check_int_range(patch, "gpuMemoryMb", 64, 65536)?;
    check_float_range(patch, "rtIntensity", 0.0, 1.0)?;
    check_int_range(patch, "spp", 1, 4096)?;

    if let Some(rec) = patch.get("recording") {
        let Some(rec_obj) = rec.as_object() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "recording must be a JSON object"));
        };
        check_int_range(rec_obj, "bitrateKbps", 100, 100000)?;
        check_enum(rec_obj, "codec", RECORDING_CODECS)?;
        if let Some(ai) = rec_obj.get("aiAllowed") {
            if !ai.is_boolean() {
                return Err(err_400("ERR_INVALID_SETTINGS", "recording.aiAllowed must be a boolean"));
            }
        }
    }
    if let Some(roots) = patch.get("assetRoots") {
        let Some(arr) = roots.as_array() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "assetRoots must be an array of strings"));
        };
        if !arr.iter().all(Value::is_string) {
            return Err(err_400("ERR_INVALID_SETTINGS", "assetRoots must be an array of strings"));
        }
    }
    if let Some(routes) = patch.get("roleRoutes") {
        let Some(routes_obj) = routes.as_object() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "roleRoutes must be a JSON object"));
        };
        for (k, v) in routes_obj {
            let Some(h) = v.as_str() else {
                return Err(err_400("ERR_INVALID_SETTINGS", format!("roleRoutes.{k} must be a string")));
            };
            if !HARNESS_KINDS.contains(&h) {
                return Err(err_400(
                    "ERR_INVALID_SETTINGS",
                    format!("roleRoutes.{k} must be one of {HARNESS_KINDS:?}, got {h:?}"),
                ));
            }
        }
    }
    if let Some(conc) = patch.get("concurrency") {
        let Some(conc_obj) = conc.as_object() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "concurrency must be a JSON object"));
        };
        check_int_range(conc_obj, "maxParallelWorkers", 1, 12)?;
        check_int_range(conc_obj, "defaultTimeoutSec", 15, 3600)?;
        if let Some(auto) = conc_obj.get("autoSpawnOnDispatch") {
            if !auto.is_boolean() {
                return Err(err_400("ERR_INVALID_SETTINGS", "concurrency.autoSpawnOnDispatch must be a boolean"));
            }
        }
        if let Some(wake) = conc_obj.get("autoWakePm") {
            if !wake.is_boolean() {
                return Err(err_400("ERR_INVALID_SETTINGS", "concurrency.autoWakePm must be a boolean"));
            }
        }
    }
    if let Some(profiles) = patch.get("agentProfiles") {
        let Some(profiles_obj) = profiles.as_object() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "agentProfiles must be a JSON object"));
        };
        for (role_key, val) in profiles_obj {
            let Some(prof) = val.as_object() else {
                return Err(err_400("ERR_INVALID_SETTINGS", format!("agentProfiles.{role_key} must be a JSON object")));
            };
            check_enum(prof, "harness", HARNESS_KINDS)?;
            if let Some(enabled) = prof.get("enabled") {
                if !enabled.is_boolean() {
                    return Err(err_400("ERR_INVALID_SETTINGS", format!("agentProfiles.{role_key}.enabled must be a boolean")));
                }
            }
            if let Some(extra) = prof.get("extraArgs") {
                if !extra.is_array() {
                    return Err(err_400("ERR_INVALID_SETTINGS", format!("agentProfiles.{role_key}.extraArgs must be an array")));
                }
            }
        }
    }
    if let Some(bins) = patch.get("harnessBinaries") {
        if !bins.is_object() {
            return Err(err_400("ERR_INVALID_SETTINGS", "harnessBinaries must be a JSON object"));
        }
    }
    Ok(())
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("serialize {}: {e}", path.display()))?;
    std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

impl SettingsStore {
    pub fn load_or_init(workspace: &Path, port: u16) -> Result<Self, String> {
        let cache = workspace.join("cache");
        std::fs::create_dir_all(&cache)
            .map_err(|e| format!("create cache dir {}: {e}", cache.display()))?;
        let settings_path = cache.join("ude-settings.json");
        let recording_policy_path = cache.join("recording-policy.json");

        let mut data = default_settings(port);
        if settings_path.exists() {
            if let Ok(raw) = std::fs::read(&settings_path) {
                if let Ok(parsed) = serde_json::from_slice::<Value>(&raw) {
                    if parsed.is_object() {
                        deep_merge(&mut data, &parsed);
                        // Migrate legacy agentProfiles.specialist -> agentProfiles.specialistCopy.
                        let parsed_profiles = parsed.get("agentProfiles").and_then(Value::as_object);
                        let has_legacy_specialist = parsed_profiles.is_some_and(|p| p.contains_key("specialist"));
                        let has_specialist_copy = parsed_profiles.is_some_and(|p| p.contains_key("specialistCopy"));
                        if has_legacy_specialist && !has_specialist_copy {
                            if let Some(legacy_val) = parsed_profiles.and_then(|p| p.get("specialist")).cloned() {
                                if let Some(profiles) = data.get_mut("agentProfiles").and_then(Value::as_object_mut) {
                                    let entry = profiles
                                        .entry("specialistCopy".to_string())
                                        .or_insert_with(|| json!({ "harness": "dsh", "model": "", "preset": "ude-specialist", "extraArgs": [], "enabled": true }));
                                    deep_merge(entry, &legacy_val);
                                    profiles.remove("specialist");
                                }
                            }
                        } else if has_legacy_specialist {
                            if let Some(profiles) = data.get_mut("agentProfiles").and_then(Value::as_object_mut) {
                                profiles.remove("specialist");
                            }
                        }
                    }
                }
            }
        }
        // Migrate legacy designMode values transparently on load.
        if let Some(obj) = data.as_object_mut() {
            if let Some(mode) = obj.get("designMode").and_then(Value::as_str) {
                match mode {
                    "rules" => { obj.insert("designMode".to_string(), Value::String("simple".to_string())); }
                    "tool" => { obj.insert("designMode".to_string(), Value::String("pro".to_string())); }
                    _ => {}
                }
            }
        }
        // Keep controlPlane host/port aligned with the running listener.
        if let Some(cp) = data.get_mut("controlPlane").and_then(Value::as_object_mut) {
            cp.insert("host".to_string(), Value::String("127.0.0.1".to_string()));
            cp.insert("port".to_string(), Value::from(port));
        }

        let store = Self { settings_path, recording_policy_path, data };
        store.persist()?;
        Ok(store)
    }

    pub fn get(&self) -> Value {
        self.data.clone()
    }

    pub fn revision(&self) -> u64 {
        self.data.get("revision").and_then(Value::as_u64).unwrap_or(1)
    }

    pub fn patch(&mut self, patch: &Value) -> Result<Value, (u16, Value)> {
        let Some(patch_obj) = patch.as_object() else {
            return Err(err_400("ERR_INVALID_SETTINGS", "settings patch must be a JSON object"));
        };
        validate_patch(patch_obj)?;

        let mut next = self.data.clone();
        if let Some(next_obj) = next.as_object_mut() {
            for (k, v) in patch_obj {
                if matches!(k.as_str(), "schemaVersion" | "revision" | "updatedAt" | "controlPlane") {
                    continue;
                }
                if matches!(k.as_str(), "roleRoutes" | "recording" | "concurrency" | "agentProfiles" | "harnessBinaries")
                    && v.is_object()
                {
                    if let Some(existing) = next_obj.get_mut(k) {
                        deep_merge(existing, v);
                        continue;
                    }
                }
                next_obj.insert(k.clone(), v.clone());
            }
            // Keep roleRoutes.<k> and agentProfiles.<k>.harness bidirectionally synced.
            if let Some(routes_patch) = patch_obj.get("roleRoutes").and_then(Value::as_object) {
                if let Some(profiles) = next_obj.get_mut("agentProfiles").and_then(Value::as_object_mut) {
                    for (role_key, h_val) in routes_patch {
                        if let Some(h) = h_val.as_str() {
                            let target_key = if role_key == "specialist" { "specialistCopy" } else { role_key.as_str() };
                            let entry = profiles
                                .entry(target_key.to_string())
                                .or_insert_with(|| json!({ "harness": h, "model": "", "preset": "", "extraArgs": [], "enabled": true }));
                            if let Some(obj) = entry.as_object_mut() {
                                obj.insert("harness".to_string(), Value::String(h.to_string()));
                            }
                        }
                    }
                }
            }
            if let Some(profiles_patch) = patch_obj.get("agentProfiles").and_then(Value::as_object) {
                if let Some(routes) = next_obj.get_mut("roleRoutes").and_then(Value::as_object_mut) {
                    for (role_key, prof_val) in profiles_patch {
                        if let Some(h) = prof_val.get("harness").and_then(Value::as_str) {
                            routes.insert(role_key.clone(), Value::String(h.to_string()));
                            if role_key == "specialistCopy" {
                                routes.insert("specialist".to_string(), Value::String(h.to_string()));
                            }
                        }
                    }
                }
            }
            let rev = self.revision().saturating_add(1);
            next_obj.insert("schemaVersion".to_string(), Value::from(SCHEMA_VERSION));
            next_obj.insert("revision".to_string(), Value::from(rev));
            next_obj.insert("updatedAt".to_string(), Value::from(unix_ms()));
        }

        self.data = next;
        self.persist().map_err(|e| (500, json!({ "ok": false, "error": "ERR_PERSIST_FAILED", "message": e })))?;
        Ok(self.data.clone())
    }

    fn persist(&self) -> Result<(), String> {
        write_json(&self.settings_path, &self.data)?;
        let ai_allowed = self.data
            .get("recording")
            .and_then(|r| r.get("aiAllowed"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        write_json(&self.recording_policy_path, &json!({ "aiAllowed": ai_allowed }))
    }
}
