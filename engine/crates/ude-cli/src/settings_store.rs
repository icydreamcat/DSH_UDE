//! Control Plane settings SSOT backed by `<workspace>/cache/ude-settings.json`
//! and mirrored `<workspace>/cache/recording-policy.json`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

pub const SCHEMA_VERSION: u64 = 2;

const DESIGN_MODES: &[&str] = &["rules", "free", "tool"];
const BLOCK_STRATEGIES: &[&str] = &["single", "pool", "split"];
const SUPERVISION_MODES: &[&str] = &["auto", "confirm_lead", "confirm_final"];
const GPU_MODES: &[&str] = &["auto", "discrete", "integrated"];
const RT_MODES: &[&str] = &["off", "engine", "vulkan"];
const CANVAS_PRESETS: &[&str] = &["1080p", "4k"];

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
        "designMode": "rules",
        "planLock": true,
        "blockStrategy": "split",
        "blockWorkers": 3,
        "blockMaxDepth": 3,
        "blockMaxWidth": 5,
        "maxLayersPerBlock": 65,
        "supervisionMode": "auto",
        "roleRoutes": {
            "lead": "dsh",
            "blockDesigner": "dsh",
            "blockExecutor": "dsh",
            "reviewer": "dsh",
            "pm": "dsh"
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
        if let Some(ai) = rec_obj.get("aiAllowed") {
            if !ai.is_boolean() {
                return Err(err_400("ERR_INVALID_SETTINGS", "recording.aiAllowed must be a boolean"));
            }
        }
    }
    if let Some(routes) = patch.get("roleRoutes") {
        if !routes.is_object() {
            return Err(err_400("ERR_INVALID_SETTINGS", "roleRoutes must be a JSON object"));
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
                    }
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
                if (k == "roleRoutes" || k == "recording") && v.is_object() {
                    if let Some(existing) = next_obj.get_mut(k) {
                        deep_merge(existing, v);
                        continue;
                    }
                }
                next_obj.insert(k.clone(), v.clone());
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
