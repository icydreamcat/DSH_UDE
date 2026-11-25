use super::*;

    #[test]
    fn creates_and_validates() {
        let mut doc = Document::new(800, 600, "#F2F2EC").unwrap();
        doc.add_rect(RectSpec {
            id: Some("a".into()),
            name: None,
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 50.0,
            corner_radius: 0.0,
            fill: "#20241C".into(),
        })
        .unwrap();
        doc.validate().unwrap();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.layers()[0].kind, LayerKind::Rect);
        assert_eq!(doc.layers()[0].opacity, 1.0);
    }

    #[test]
    fn rejects_duplicate_ids() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        let spec = RectSpec {
            id: Some("a".into()),
            name: None,
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            corner_radius: 0.0,
            fill: "#000000".into(),
        };
        doc.add_rect(spec.clone()).unwrap();
        assert!(doc.add_rect(spec).is_err());
    }

    #[test]
    fn rejects_bad_canvas() {
        assert!(Document::new(0, 100, "#FFFFFF").is_err());
        assert!(Document::new(9000, 100, "#FFFFFF").is_err());
    }

    #[test]
    fn rejects_bad_fill() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        assert!(
            doc.add_rect(RectSpec::new(0.0, 0.0, 10.0, 10.0, "not-a-colour"))
                .is_err()
        );
    }

    #[test]
    fn adds_text_and_image_layers() {
        let mut doc = Document::new(400, 300, "#FFFFFF").unwrap();
        let mut text = LayerSpec::new(LayerKind::Text, 20.0, 20.0, 300.0, 80.0);
        text.text = Some(TextSpec {
            text: "Hello".into(),
            size: 32.0,
            font: "Arial".into(),
            weight: 600,
            color: "#111111".into(),
            align: TextAlign::Left,
            line_height: 1.2,
            italic: false,
            vertical: false,
            runs: Vec::new(),
        });
        doc.add_layer(text).unwrap();

        let mut image = LayerSpec::new(LayerKind::Image, 20.0, 120.0, 200.0, 120.0);
        image.image = Some(ImageSpec {
            src: "assets/sample.png".into(),
            fit: ImageFit::Cover,
        });
        image.opacity = 0.8;
        image.blend = BlendMode::Multiply;
        doc.add_layer(image).unwrap();
        doc.validate().unwrap();

        assert_eq!(doc.layers()[1].blend, BlendMode::Multiply);
        assert!((doc.layers()[1].opacity - 0.8).abs() < 1e-6);
    }

    #[test]
    fn v1_document_still_deserializes() {
        let json = r##"{
            "schema_version": 1,
            "canvas": {"width": 100, "height": 100, "background": "#FFFFFF"},
            "layers": [{"id":"a","name":"a","visible":true,"x":0,"y":0,"w":10,"h":10,"fill":"#000000"}]
        }"##;
        let doc: Document = serde_json::from_str(json).unwrap();
        assert_eq!(doc.schema_version, 1);
        assert_eq!(doc.layers()[0].kind, LayerKind::Rect);
        assert_eq!(doc.layers()[0].opacity, 1.0);
        assert_eq!(doc.layers()[0].blend, BlendMode::Normal);
        doc.validate().unwrap();
    }

    #[test]
    fn v2_flat_effects_and_filters_become_plain_entries() {
        let json = r##"{
            "schema_version": 2,
            "canvas": {"width": 100, "height": 100, "background": "#FFFFFF"},
            "layers": [{
                "id": "a", "name": "a", "visible": true,
                "x": 0, "y": 0, "w": 100, "h": 100, "fill": "#C83232",
                "effects": [{
                    "type": "dropShadow", "color": "#000000", "opacity": 0.5,
                    "angle": 135, "distance": 4, "spread": 0, "size": 2
                }]
            }],
            "filters": [{"type": "posterize", "levels": 4}]
        }"##;
        let doc: Document = serde_json::from_str(json).unwrap();
        assert_eq!(doc.schema_version, 2);
        assert_eq!(doc.layers()[0].effects.len(), 1);
        assert!(doc.layers()[0].effects[0].scope().is_none());
        assert_eq!(doc.filters().len(), 1);
        assert!(doc.filters()[0].scope().is_none());
        doc.validate().unwrap();
    }

    #[test]
    fn rejects_invalid_mask_and_transform() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.fill = Some("#000000".into());
        layer.mask = Some(MaskSpec::Ellipse {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 10.0,
            feather: 0.0,
            invert: false,
            opacity: 1.0,
        });
        assert!(doc.add_layer(layer).is_err());

        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.fill = Some("#000000".into());
        layer.transform.scale_x = 0.0;
        assert!(doc.add_layer(layer).is_err());
    }

    #[test]
    fn evaluates_keyframes_and_duration() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        doc.set_duration(3, Some("30/1".into())).unwrap();
        let mut layer = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
        layer.id = Some("a".into());
        layer.fill = Some("#000000".into());
        doc.add_layer(layer).unwrap();
        doc.set_keyframe(
            "a",
            "x",
            Keyframe {
                frame: 0,
                value: 0.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "x",
            Keyframe {
                frame: 2,
                value: 10.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();

        assert_eq!(doc.evaluate(0).unwrap().layers()[0].x, 0.0);
        assert_eq!(doc.evaluate(1).unwrap().layers()[0].x, 5.0);
        assert_eq!(doc.evaluate(2).unwrap().layers()[0].x, 10.0);

        doc.add_effect(
            "a",
            EffectEntry::Scoped {
                id: Some("fx".into()),
                effect: LayerEffect::ColorOverlay {
                    color: "#FF0000".into(),
                    opacity: 0.2,
                    blend: BlendMode::Normal,
                },
                scope: None,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "effects.fx.opacity",
            Keyframe {
                frame: 0,
                value: 0.2,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_keyframe(
            "a",
            "effects.fx.opacity",
            Keyframe {
                frame: 2,
                value: 0.8,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        let evaluated = doc.evaluate(1).unwrap();
        let effect = serde_json::to_value(evaluated.layers()[0].effects[0].effect()).unwrap();
        assert!((effect["opacity"].as_f64().unwrap() - 0.5).abs() < 1e-6);

        doc.add_filter(FilterEntry::Plain(crate::filter::CanvasFilter::Blur {
            radius: 2.0,
        }))
        .unwrap();
        let filter_id = doc.filters()[0].id().unwrap().to_string();
        doc.set_filter_keyframe(
            &format!("filters.{filter_id}.radius"),
            Keyframe {
                frame: 0,
                value: 2.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        doc.set_filter_keyframe(
            &format!("filters.{filter_id}.radius"),
            Keyframe {
                frame: 2,
                value: 6.0,
                easing: Easing::Linear,
            },
        )
        .unwrap();
        let evaluated = doc.evaluate(1).unwrap();
        let filter = serde_json::to_value(evaluated.filters()[0].filter()).unwrap();
        assert!((filter["radius"].as_f64().unwrap() - 4.0).abs() < 1e-6);

        doc.set_layer_timing(
            "a",
            LayerTiming {
                start_frame: 1,
                end_frame: Some(2),
            },
        )
        .unwrap();
        assert!(!doc.evaluate(0).unwrap().layers()[0].visible);
        assert!(doc.evaluate(1).unwrap().layers()[0].visible);
        assert!(!doc.evaluate(2).unwrap().layers()[0].visible);

        assert!(
            doc.set_keyframe(
                "a",
                "bad",
                Keyframe {
                    frame: 0,
                    value: 1.0,
                    easing: Easing::Linear
                }
            )
            .is_err()
        );
    }

    #[test]
    fn mask_keyframes_interpolate() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        doc.set_duration(60, Some("30/1".into())).unwrap();
        let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 100.0, 100.0);
        spec.fill = Some("#FFFFFF".into());
        spec.mask_keys = vec![
            MaskKeyframe {
                frame: 0,
                mask: MaskSpec::Path {
                    points: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]],
                    feather: 0.0,
                    invert: false,
                    opacity: 1.0,
                },
            },
            MaskKeyframe {
                frame: 30,
                mask: MaskSpec::Path {
                    points: vec![[50.0, 50.0], [100.0, 50.0], [100.0, 100.0]],
                    feather: 0.0,
                    invert: false,
                    opacity: 1.0,
                },
            },
        ];
        doc.add_layer(spec).unwrap();
        let evaluated = doc.evaluate(15).unwrap();
        let mask = evaluated.layers()[0].mask.as_ref().expect("mask");
        if let MaskSpec::Path { points, .. } = mask {
            assert!((points[0][0] - 25.0).abs() < 0.001, "{points:?}");
        } else {
            panic!("expected path mask");
        }
    }

    #[test]
    fn path_layer_validates_and_adds() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 100.0, 100.0);
        spec.path = Some(PathSpec {
            points: vec![[0.1, 0.8], [0.4, 0.2], [0.9, 0.6]],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "evenodd".into(),
            stroke: "#FFFFFF".into(),
            width: 3.0,
            closed: false,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        let layer = doc.add_layer(spec).unwrap().clone();
        assert_eq!(layer.kind, LayerKind::Path);
        doc.validate().unwrap();
    }

    #[test]
    fn path_layer_rejects_bad_geometry() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, 100.0, 100.0);
        spec.path = Some(PathSpec {
            points: vec![[0.1, 1.2]],
            subpaths: Vec::new(),
            fill: None,
            holes: Vec::new(),
            fill_rule: "evenodd".into(),
            stroke: "#FFFFFF".into(),
            width: 3.0,
            closed: false,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        assert!(doc.add_layer(spec).is_err());
    }

    #[test]
    fn particle_layer_validates_and_adds() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 20_000,
            seed: 7,
            colors: vec!["#FFFFFF".into()],
            size_min: 1.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: -0.01,
            speed_jitter: 0.2,
            alpha_min: 0.2,
            alpha_max: 1.0,
            wrap: true,
        });
        let layer = doc.add_layer(spec).unwrap().clone();
        assert_eq!(layer.kind, LayerKind::Particle);
        doc.validate().unwrap();
    }

    #[test]
    fn particle_layer_rejects_bad_count_and_size() {
        let mut doc = Document::new(100, 100, "#000000").unwrap();
        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 0,
            seed: 1,
            colors: vec!["#FFFFFF".into()],
            size_min: 1.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: 0.0,
            speed_jitter: 0.0,
            alpha_min: 0.0,
            alpha_max: 1.0,
            wrap: true,
        });
        assert!(doc.add_layer(spec).is_err());

        let mut spec = LayerSpec::new(LayerKind::Particle, 0.0, 0.0, 100.0, 100.0);
        spec.particle = Some(ParticleSpec {
            count: 10,
            seed: 1,
            colors: vec!["#FFFFFF".into()],
            size_min: 8.0,
            size_max: 3.0,
            speed_x: 0.0,
            speed_y: 0.0,
            speed_jitter: 0.0,
            alpha_min: 0.0,
            alpha_max: 1.0,
            wrap: true,
        });
        assert!(doc.add_layer(spec).is_err());
    }

    #[test]
    fn groups_flatten_to_children() {
        let mut doc = Document::new(100, 100, "#FFFFFF").unwrap();
        for id in ["a", "b"] {
            let mut spec = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 10.0, 10.0);
            spec.id = Some(id.into());
            spec.fill = Some("#000000".into());
            doc.add_layer(spec).unwrap();
        }
        doc.group_layers(
            &["a".to_string(), "b".to_string()],
            Some("g".into()),
            Some("group".into()),
        )
        .unwrap();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.flatten_layers().len(), 3);
        assert_eq!(doc.renderable_layers().len(), 1);
        assert_eq!(doc.renderable_layers()[0].kind, LayerKind::Group);
        assert_eq!(doc.ungroup("g").unwrap(), 2);
        assert_eq!(doc.layers().len(), 2);
    }
