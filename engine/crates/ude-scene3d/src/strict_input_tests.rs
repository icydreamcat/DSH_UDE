//! Strict input deserialization tests: misspelled aliases must fail loudly.

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Camera, MaterialSpec, Object, Scene3d};

    #[test]
    fn camera_rejects_fov_deg_alias() {
        let value = json!({
            "position": [0.0, 1.0, 3.0],
            "target": [0.0, 0.0, 0.0],
            "fov_deg": 30.0
        });
        assert!(serde_json::from_value::<Camera>(value).is_err());
    }

    #[test]
    fn camera_rejects_pos_and_eye_aliases() {
        for key in ["pos", "eye"] {
            let value = json!({
                key: [0.0, 1.0, 3.0],
                "target": [0.0, 0.0, 0.0]
            });
            assert!(serde_json::from_value::<Camera>(value).is_err(), "{key}");
        }
    }

    #[test]
    fn object_rejects_center_and_rotation_deg_aliases() {
        for key in ["center", "rotation_deg"] {
            let value = json!({
                "shape": "box",
                key: [0.0, 0.0, 0.0]
            });
            assert!(serde_json::from_value::<Object>(value).is_err(), "{key}");
        }
    }

    #[test]
    fn material_rejects_metallic_alias() {
        let value = json!({ "metallic": 0.8 });
        assert!(serde_json::from_value::<MaterialSpec>(value).is_err());
    }

    #[test]
    fn scene_rejects_nested_aliases() {
        let value = json!({
            "camera": {
                "position": [0.0, 1.0, 3.0],
                "target": [0.0, 0.0, 0.0],
                "fov_deg": 30.0
            },
            "objects": []
        });
        assert!(serde_json::from_value::<Scene3d>(value).is_err());
    }
}
