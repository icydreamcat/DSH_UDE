//! Document mutating and inspection operations.

use super::*;

impl Document {
    /// Create an empty document. Validates canvas and background immediately.
    pub fn new(width: u32, height: u32, background: impl Into<String>) -> Result<Self> {
        let doc = Self {
            schema_version: SCHEMA_VERSION,
            meta: Meta::default(),
            composition: Composition {
                id: "comp-1".to_string(),
                name: "Untitled".to_string(),
                canvas: Canvas {
                    width,
                    height,
                    background: background.into(),
                },
                duration: Duration::default(),
                layers: Vec::new(),
                filters: Vec::new(),
                filter_keyframes: BTreeMap::new(),
                audio: None,
                audio_tracks: Vec::new(),
            },
            precomps: BTreeMap::new(),
            assets: Vec::new(),
            extensions: BTreeMap::new(),
        };
        doc.validate()?;
        Ok(doc)
    }

    pub fn canvas(&self) -> &Canvas {
        &self.composition.canvas
    }

    pub fn layers(&self) -> &[Layer] {
        &self.composition.layers
    }

    pub fn layers_mut(&mut self) -> &mut Vec<Layer> {
        &mut self.composition.layers
    }

    /// All layers, depth-first, including group members.
    pub fn flatten_layers(&self) -> Vec<&Layer> {
        let mut out = Vec::new();
        collect_layers(&self.composition.layers, &mut out);
        out
    }

    /// Visible non-group layers in z-order; a hidden group hides its children.
    pub fn renderable_layers(&self) -> Vec<&Layer> {
        let mut out = Vec::new();
        collect_renderable(&self.composition.layers, &mut out);
        out
    }

    pub fn group_layers(
        &mut self,
        layer_ids: &[String],
        id: Option<String>,
        name: Option<String>,
    ) -> Result<&Layer> {
        if layer_ids.is_empty() {
            return Err(UdeError::InvalidDocument(
                "group needs at least one layer".to_string(),
            ));
        }
        let mut indices = Vec::new();
        for layer_id in layer_ids {
            let index = self
                .composition
                .layers
                .iter()
                .position(|layer| &layer.id == layer_id)
                .ok_or_else(|| {
                    UdeError::InvalidDocument(format!("unknown top-level layer id \"{layer_id}\""))
                })?;
            indices.push(index);
        }
        indices.sort_unstable();
        indices.dedup();
        let insert_at = indices[0];
        let mut children = Vec::new();
        for index in indices.iter().rev() {
            children.push(self.composition.layers.remove(*index));
        }
        children.reverse();
        let group_id = id.unwrap_or_else(|| format!("group-{}", self.composition.layers.len() + 1));
        if self
            .composition
            .layers
            .iter()
            .any(|layer| layer.id == group_id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{group_id}\""
            )));
        }
        let group = Layer {
            id: group_id.clone(),
            name: name.unwrap_or_else(|| group_id.clone()),
            visible: true,
            kind: LayerKind::Group,
            x: 0.0,
            y: 0.0,
            w: self.composition.canvas.width as f32,
            h: self.composition.canvas.height as f32,
            corner_radius: 0.0,
            fill: None,
            opacity: 1.0,
            fill_opacity: 1.0,
            blend: BlendMode::Normal,
            transform: Transform::default(),
            timing: LayerTiming::default(),
            text: None,
            image: None,
            video: None,
            particle: None,
            path: None,
            scene3d: None,
            material: None,
            material_graph: None,
            mask: None,
            mask_keys: Vec::new(),
            effects: Vec::new(),
            keyframes: BTreeMap::new(),
            children,
            precomp_id: None,
            evaluated_frame: 0,
        };
        let insert_at = insert_at.min(self.composition.layers.len());
        self.composition.layers.insert(insert_at, group);
        Ok(&self.composition.layers[insert_at])
    }

    pub fn ungroup(&mut self, group_id: &str) -> Result<usize> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown group id \"{group_id}\"")))?;
        let group = self.composition.layers.remove(index);
        let count = group.children.len();
        for (offset, child) in group.children.into_iter().enumerate() {
            self.composition.layers.insert(index + offset, child);
        }
        Ok(count)
    }

    /// Convert a top-level group into a precomp composition + precomp layer.
    pub fn precomp_from_group(&mut self, group_id: &str) -> Result<&Layer> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown group id \"{group_id}\"")))?;
        let group = self.composition.layers[index].clone();
        let composition = Composition {
            id: group.id.clone(),
            name: group.name.clone(),
            canvas: self.composition.canvas.clone(),
            duration: self.composition.duration.clone(),
            layers: group.children.clone(),
            filters: Vec::new(),
            filter_keyframes: BTreeMap::new(),
            audio: None,
            audio_tracks: Vec::new(),
        };
        self.precomps.insert(group.id.clone(), composition);
        let mut layer = group;
        layer.kind = LayerKind::Precomp;
        layer.children.clear();
        layer.precomp_id = Some(layer.id.clone());
        self.composition.layers[index] = layer;
        Ok(&self.composition.layers[index])
    }

    /// Convert a precomp layer back to an editable group.
    pub fn group_from_precomp(&mut self, layer_id: &str) -> Result<usize> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id && layer.kind == LayerKind::Precomp)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown precomp layer \"{layer_id}\""))
            })?;
        let precomp_id = self.composition.layers[index]
            .precomp_id
            .clone()
            .ok_or_else(|| UdeError::InvalidDocument("precomp layer has no id".to_string()))?;
        let composition = self.precomps.remove(&precomp_id).ok_or_else(|| {
            UdeError::InvalidDocument(format!("unknown precomp \"{precomp_id}\""))
        })?;
        let count = composition.layers.len();
        let layer = &mut self.composition.layers[index];
        layer.kind = LayerKind::Group;
        layer.children = composition.layers;
        layer.precomp_id = None;
        Ok(count)
    }

    pub fn filters(&self) -> &[FilterEntry] {
        &self.composition.filters
    }

    pub fn filters_mut(&mut self) -> &mut Vec<FilterEntry> {
        &mut self.composition.filters
    }

    /// Assign stable ids to legacy effect/filter entries. Safe to call repeatedly.
    pub fn ensure_ids(&mut self) {
        for layer in &mut self.composition.layers {
            for (index, effect) in layer.effects.iter_mut().enumerate() {
                let fallback = format!("fx-{}-{}", layer.id, index + 1);
                effect.ensure_id(&fallback);
            }
        }
        for (index, filter) in self.composition.filters.iter_mut().enumerate() {
            filter.ensure_id(&format!("filter-{}", index + 1));
        }
    }

    /// Add a layer and make sure its effect ids are stable.
    pub fn next_effect_id(&self, layer_id: &str) -> String {
        let layer = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id);
        let mut index = 1;
        loop {
            let candidate = format!("fx-{layer_id}-{index}");
            let exists = layer
                .map(|layer| {
                    layer
                        .effects
                        .iter()
                        .any(|effect| effect.id() == Some(candidate.as_str()))
                })
                .unwrap_or(false);
            if !exists {
                return candidate;
            }
            index += 1;
        }
    }

    pub fn next_filter_id(&self) -> String {
        let mut index = 1;
        loop {
            let candidate = format!("filter-{index}");
            if !self
                .composition
                .filters
                .iter()
                .any(|filter| filter.id() == Some(candidate.as_str()))
            {
                return candidate;
            }
            index += 1;
        }
    }

    pub fn delete_layer(&mut self, layer_id: &str) -> Result<Layer> {
        let index = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        Ok(self.composition.layers.remove(index))
    }

    pub fn reorder_layer(&mut self, layer_id: &str, index: usize) -> Result<()> {
        let current = self
            .composition
            .layers
            .iter()
            .position(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let target = index.min(self.composition.layers.len().saturating_sub(1));
        let layer = self.composition.layers.remove(current);
        self.composition.layers.insert(target, layer);
        Ok(())
    }

    pub fn duplicate_layer(&mut self, layer_id: &str, new_id: Option<String>) -> Result<&Layer> {
        let source = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .cloned()
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let new_id = new_id.unwrap_or_else(|| format!("{layer_id}-copy"));
        if self
            .composition
            .layers
            .iter()
            .any(|layer| layer.id == new_id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{new_id}\""
            )));
        }
        let mut copy = source;
        copy.id = new_id.clone();
        copy.name = format!("{} copy", copy.name);
        self.composition.layers.push(copy);
        Ok(self.composition.layers.last().expect("just pushed"))
    }

    /// Add a rectangle layer (M1 compatibility wrapper).
    pub fn add_rect(&mut self, spec: RectSpec) -> Result<&Layer> {
        let mut layer = LayerSpec::new(LayerKind::Rect, spec.x, spec.y, spec.w, spec.h);
        layer.id = spec.id;
        layer.name = spec.name;
        layer.corner_radius = spec.corner_radius;
        layer.fill = Some(spec.fill);
        self.add_layer(layer)
    }

    /// Add any M3 layer kind. IDs must be unique.
    pub fn add_layer(&mut self, spec: LayerSpec) -> Result<&Layer> {
        if self.composition.layers.len() >= MAX_LAYERS {
            return Err(UdeError::InvalidDocument(format!(
                "layer limit is {MAX_LAYERS}"
            )));
        }

        let id = spec
            .id
            .unwrap_or_else(|| format!("layer-{}", self.composition.layers.len() + 1));
        if id.trim().is_empty() {
            return Err(UdeError::InvalidDocument("layer id is empty".to_string()));
        }
        if self.composition.layers.iter().any(|layer| layer.id == id) {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate layer id \"{id}\""
            )));
        }
        if !spec.x.is_finite() || !spec.y.is_finite() || !spec.w.is_finite() || !spec.h.is_finite()
        {
            return Err(UdeError::InvalidDocument(
                "layer coordinates must be finite".to_string(),
            ));
        }
        if spec.w <= 0.0 || spec.h <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "layer width and height must be positive".to_string(),
            ));
        }
        if !spec.corner_radius.is_finite() || spec.corner_radius < 0.0 {
            return Err(UdeError::InvalidDocument(
                "layer corner_radius must be finite and >= 0".to_string(),
            ));
        }
        if !spec.opacity.is_finite() || !(0.0..=1.0).contains(&spec.opacity) {
            return Err(UdeError::InvalidDocument(format!(
                "layer opacity must be in [0, 1], got {}",
                spec.opacity
            )));
        }
        if !spec.fill_opacity.is_finite() || !(0.0..=1.0).contains(&spec.fill_opacity) {
            return Err(UdeError::InvalidDocument(format!(
                "layer fill_opacity must be in [0, 1], got {}",
                spec.fill_opacity
            )));
        }
        spec.transform.validate()?;

        validate_content(
            spec.kind,
            spec.fill.as_deref(),
            spec.text.as_ref(),
            spec.image.as_ref(),
            spec.video.as_ref(),
            spec.particle.as_ref(),
            spec.path.as_ref(),
            spec.scene3d.as_ref(),
        )?;
        if let Some(mask) = &spec.mask {
            mask.validate()?;
        }
        for effect in &spec.effects {
            effect.validate()?;
        }

        let material = spec.material;
        let fill = material
            .as_ref()
            .and_then(|material| material.base_color.clone())
            .or(spec.fill);
        let opacity = material
            .as_ref()
            .map(|material| material.opacity.clamp(0.0, 1.0))
            .unwrap_or(spec.opacity);
        let mut effects = spec.effects;
        for (index, effect) in effects.iter_mut().enumerate() {
            effect.ensure_id(&format!("fx-{id}-{}", index + 1));
        }
        let layer = Layer {
            name: spec.name.unwrap_or_else(|| id.clone()),
            id,
            visible: true,
            kind: spec.kind,
            x: spec.x,
            y: spec.y,
            w: spec.w,
            h: spec.h,
            corner_radius: spec.corner_radius,
            fill,
            opacity,
            fill_opacity: spec.fill_opacity,
            blend: spec.blend,
            transform: spec.transform,
            timing: spec.timing,
            text: spec.text,
            image: spec.image,
            video: spec.video,
            particle: spec.particle,
            path: spec.path,
            scene3d: spec.scene3d,
            material,
            material_graph: spec.material_graph,
            mask: spec.mask,
            mask_keys: spec.mask_keys,
            effects,
            keyframes: spec.keyframes,
            children: spec.children,
            precomp_id: spec.precomp_id,
            evaluated_frame: 0,
        };
        self.composition.layers.push(layer);
        Ok(self.composition.layers.last().expect("just pushed"))
    }

    /// Append one layer effect. Validates the entry before mutating the layer.
    pub fn add_effect(&mut self, layer_id: &str, effect: EffectEntry) -> Result<&Layer> {
        effect.validate()?;
        let mut effect = effect;
        if effect.id().is_none() {
            let id = self.next_effect_id(layer_id);
            effect.ensure_id(&id);
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.effects.push(effect);
        Ok(layer)
    }

    /// Append one canvas filter. Validates before mutating the document.
    pub fn add_filter(&mut self, filter: FilterEntry) -> Result<()> {
        filter.validate()?;
        let mut filter = filter;
        if filter.id().is_none() {
            let id = self.next_filter_id();
            filter.ensure_id(&id);
        }
        self.composition.filters.push(filter);
        Ok(())
    }

    /// Set or clear one layer's mask.
    pub fn set_mask(&mut self, layer_id: &str, mask: Option<MaskSpec>) -> Result<&Layer> {
        if let Some(mask) = &mask {
            mask.validate()?;
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.mask = mask;
        Ok(layer)
    }

    /// Upsert a keyed mask snapshot on one layer.
    pub fn set_mask_keyframe(
        &mut self,
        layer_id: &str,
        frame: u32,
        mask: MaskSpec,
    ) -> Result<&Layer> {
        mask.validate()?;
        if frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "mask keyframe frame {frame} is outside duration {}",
                self.composition.duration.frames
            )));
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        match layer
            .mask_keys
            .binary_search_by_key(&frame, |item| item.frame)
        {
            Ok(index) => layer.mask_keys[index].mask = mask,
            Err(index) => layer.mask_keys.insert(index, MaskKeyframe { frame, mask }),
        }
        Ok(layer)
    }

    /// Reflow a text-split group with a new character advance. Only top-level groups.
    pub fn reflow_text_group(&mut self, group_id: &str, advance: f32) -> Result<usize> {
        if !advance.is_finite() || advance <= 0.0 {
            return Err(UdeError::InvalidDocument(
                "advance must be positive".to_string(),
            ));
        }
        let group = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == group_id && layer.kind == LayerKind::Group)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown text group \"{group_id}\""))
            })?;
        let mut x = None;
        let mut y = 0.0;
        let mut line_step = 0.0;
        let mut count = 0;
        for child in &mut group.children {
            let Some(text) = child.text.as_ref() else {
                continue;
            };
            if line_step <= 0.0 {
                line_step = text.size * text.line_height;
            }
            if x.is_none() {
                x = Some(child.x);
                y = child.y;
            }
            if text.text.chars().count() > 1 {
                child.x = x.unwrap();
                child.y = y;
                y += line_step;
                count += 1;
            } else {
                child.x = x.unwrap();
                child.y = y;
                x = Some(x.unwrap() + advance);
                count += 1;
            }
        }
        Ok(count)
    }

    /// Set one layer's transform.
    pub fn set_transform(&mut self, layer_id: &str, transform: Transform) -> Result<&Layer> {
        transform.validate()?;
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.transform = transform;
        Ok(layer)
    }

    /// Set one layer's in/out timing.
    pub fn set_layer_timing(&mut self, layer_id: &str, timing: LayerTiming) -> Result<&Layer> {
        timing.validate(self.composition.duration.frames)?;
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        layer.timing = timing;
        Ok(layer)
    }

    pub fn set_audio(&mut self, audio: Option<AudioTrack>) -> Result<()> {
        self.composition.audio_tracks.clear();
        self.composition.audio = None;
        if let Some(audio) = audio {
            self.add_audio_track(audio)?;
        }
        Ok(())
    }

    pub fn add_audio_track(&mut self, audio: AudioTrack) -> Result<&AudioTrack> {
        validate_audio_track(&audio)?;
        let mut audio = audio;
        if audio.id.trim().is_empty() {
            let mut index = self.composition.audio_tracks.len() + 1;
            loop {
                let candidate = format!("audio-{index}");
                if !self
                    .composition
                    .audio_tracks
                    .iter()
                    .any(|track| track.id == candidate)
                {
                    audio.id = candidate;
                    break;
                }
                index += 1;
            }
        }
        if self
            .composition
            .audio_tracks
            .iter()
            .any(|track| track.id == audio.id)
        {
            return Err(UdeError::InvalidDocument(format!(
                "duplicate audio id \"{}\"",
                audio.id
            )));
        }
        self.composition.audio_tracks.push(audio);
        Ok(self.composition.audio_tracks.last().expect("just pushed"))
    }

    pub fn update_audio_track(
        &mut self,
        id: &str,
        src: Option<String>,
        offset_frames: Option<i64>,
        volume: Option<f32>,
    ) -> Result<&AudioTrack> {
        let track = self
            .composition
            .audio_tracks
            .iter_mut()
            .find(|track| track.id == id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown audio id \"{id}\"")))?;
        if let Some(src) = src {
            track.src = src;
        }
        if let Some(offset) = offset_frames {
            track.offset_frames = offset;
        }
        if let Some(volume) = volume {
            track.volume = volume;
        }
        validate_audio_track(track)?;
        Ok(track)
    }

    pub fn remove_audio_track(&mut self, id: &str) -> Result<AudioTrack> {
        let index = self
            .composition
            .audio_tracks
            .iter()
            .position(|track| track.id == id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown audio id \"{id}\"")))?;
        Ok(self.composition.audio_tracks.remove(index))
    }

    pub fn all_audio_tracks(&self) -> Vec<&AudioTrack> {
        let mut tracks: Vec<&AudioTrack> = self.composition.audio.iter().collect();
        tracks.extend(self.composition.audio_tracks.iter());
        tracks
    }

    /// Set or replace one numeric keyframe. Frames must be inside the duration.
    fn validate_filter_property(&self, property: &str) -> Result<()> {
        validate_property(property)?;
        let Some((filter_id, field)) = parse_filter_property(property) else {
            return Ok(());
        };
        let entry = self
            .composition
            .filters
            .iter()
            .find(|entry| entry.id() == Some(filter_id))
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown filter id \"{filter_id}\""))
            })?;
        let json = serde_json::to_value(entry.filter())?;
        if !json.get(field).is_some_and(serde_json::Value::is_number) {
            return Err(UdeError::InvalidDocument(format!(
                "filter \"{filter_id}\" field \"{field}\" is not numeric"
            )));
        }
        Ok(())
    }

    pub fn set_filter_keyframe(&mut self, property: &str, keyframe: Keyframe) -> Result<()> {
        self.validate_filter_property(property)?;
        if keyframe.frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {}",
                keyframe.frame, self.composition.duration.frames
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        let track = self
            .composition
            .filter_keyframes
            .entry(property.to_string())
            .or_default();
        match track.binary_search_by_key(&keyframe.frame, |item| item.frame) {
            Ok(index) => track[index] = keyframe,
            Err(index) => track.insert(index, keyframe),
        }
        Ok(())
    }

    pub fn remove_filter_keyframe(&mut self, property: &str, frame: u32) -> Result<()> {
        let track = self
            .composition
            .filter_keyframes
            .get_mut(property)
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("no keyframes for property \"{property}\""))
            })?;
        let index = track
            .iter()
            .position(|keyframe| keyframe.frame == frame)
            .ok_or_else(|| UdeError::InvalidDocument(format!("no keyframe at frame {frame}")))?;
        track.remove(index);
        if track.is_empty() {
            self.composition.filter_keyframes.remove(property);
        }
        Ok(())
    }

    fn validate_keyframe_property(&self, layer_id: &str, property: &str) -> Result<()> {
        validate_property(property)?;
        let Some((effect_id, field)) = parse_effect_property(property) else {
            return Ok(());
        };
        let layer = self
            .composition
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let entry = layer
            .effects
            .iter()
            .find(|entry| entry.id() == Some(effect_id))
            .ok_or_else(|| {
                UdeError::InvalidDocument(format!("unknown effect id \"{effect_id}\""))
            })?;
        let json = serde_json::to_value(entry.effect())?;
        if !json.get(field).is_some_and(serde_json::Value::is_number) {
            return Err(UdeError::InvalidDocument(format!(
                "effect \"{effect_id}\" field \"{field}\" is not numeric"
            )));
        }
        Ok(())
    }

    pub fn set_keyframe(
        &mut self,
        layer_id: &str,
        property: &str,
        keyframe: Keyframe,
    ) -> Result<()> {
        self.validate_keyframe_property(layer_id, property)?;
        if keyframe.frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "keyframe frame {} is outside duration {}",
                keyframe.frame, self.composition.duration.frames
            )));
        }
        if !keyframe.value.is_finite() {
            return Err(UdeError::InvalidDocument(
                "keyframe value must be finite".to_string(),
            ));
        }
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let track = layer.keyframes.entry(property.to_string()).or_default();
        match track.binary_search_by_key(&keyframe.frame, |item| item.frame) {
            Ok(index) => track[index] = keyframe,
            Err(index) => track.insert(index, keyframe),
        }
        Ok(())
    }

    pub fn remove_keyframe(&mut self, layer_id: &str, property: &str, frame: u32) -> Result<()> {
        let layer = self
            .composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| UdeError::InvalidDocument(format!("unknown layer id \"{layer_id}\"")))?;
        let track = layer.keyframes.get_mut(property).ok_or_else(|| {
            UdeError::InvalidDocument(format!("no keyframes for property \"{property}\""))
        })?;
        let index = track
            .iter()
            .position(|keyframe| keyframe.frame == frame)
            .ok_or_else(|| UdeError::InvalidDocument(format!("no keyframe at frame {frame}")))?;
        track.remove(index);
        if track.is_empty() {
            layer.keyframes.remove(property);
        }
        Ok(())
    }

    pub fn set_duration(&mut self, frames: u32, fps: Option<String>) -> Result<()> {
        if frames == 0 {
            return Err(UdeError::InvalidDocument(
                "duration frames must be >= 1".to_string(),
            ));
        }
        if let Some(fps) = &fps {
            parse_fps(fps)?;
        }
        let previous = self.composition.duration.clone();
        self.composition.duration.frames = frames;
        if let Some(fps) = fps {
            self.composition.duration.fps = fps;
        }
        for layer in self.flatten_layers() {
            for (property, track) in &layer.keyframes {
                if let Err(error) = validate_track(property, track, frames) {
                    self.composition.duration = previous;
                    return Err(error);
                }
            }
            if let Err(error) = layer.timing.validate(frames) {
                self.composition.duration = previous;
                return Err(error);
            }
        }
        for (property, track) in &self.composition.filter_keyframes {
            if let Err(error) = validate_track(property, track, frames) {
                self.composition.duration = previous;
                return Err(error);
            }
        }
        Ok(())
    }

    /// Evaluate all keyframed numeric properties at a frame.
    pub fn evaluate(&self, frame: u32) -> Result<Document> {
        if frame >= self.composition.duration.frames {
            return Err(UdeError::InvalidDocument(format!(
                "frame {frame} is outside duration {}",
                self.composition.duration.frames
            )));
        }
        let mut doc = self.clone();
        let duration = doc.composition.duration.frames;
        evaluate_layer_list(&mut doc.composition.layers, frame, duration)?;
        let filter_values: Vec<(String, f32)> = doc
            .composition
            .filter_keyframes
            .iter()
            .filter_map(|(property, track)| {
                if track.is_empty() {
                    None
                } else {
                    Some((property.clone(), sample_track(track, frame)))
                }
            })
            .collect();
        for (property, value) in filter_values {
            apply_filter_value(&mut doc.composition.filters, &property, value)?;
        }
        Ok(doc)
    }

    /// Validate the whole document. Cheap enough for every render.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version == 0 || self.schema_version > SCHEMA_VERSION {
            return Err(UdeError::InvalidDocument(format!(
                "unsupported schema_version {} (max {SCHEMA_VERSION})",
                self.schema_version
            )));
        }
        let canvas = &self.composition.canvas;
        if canvas.width == 0 || canvas.height == 0 {
            return Err(UdeError::InvalidDocument(
                "canvas width and height must be positive".to_string(),
            ));
        }
        if canvas.width > MAX_CANVAS || canvas.height > MAX_CANVAS {
            return Err(UdeError::InvalidDocument(format!(
                "canvas exceeds {MAX_CANVAS}x{MAX_CANVAS}"
            )));
        }
        parse_hex(&canvas.background)?;
        if self.composition.duration.frames == 0 {
            return Err(UdeError::InvalidDocument(
                "duration frames must be >= 1".to_string(),
            ));
        }
        parse_fps(&self.composition.duration.fps)?;
        if self.composition.layers.len() > MAX_LAYERS {
            return Err(UdeError::InvalidDocument(format!(
                "layer limit is {MAX_LAYERS}"
            )));
        }
        for filter in &self.composition.filters {
            filter.validate()?;
        }
        for (property, track) in &self.composition.filter_keyframes {
            validate_track(property, track, self.composition.duration.frames)?;
            self.validate_filter_property(property)?;
        }
        for audio in self.all_audio_tracks() {
            validate_audio_track(audio)?;
        }

        let mut seen = HashSet::new();
        for layer in self.flatten_layers() {
            if layer.id.trim().is_empty() {
                return Err(UdeError::InvalidDocument("layer id is empty".to_string()));
            }
            if !seen.insert(layer.id.as_str()) {
                return Err(UdeError::InvalidDocument(format!(
                    "duplicate layer id \"{}\"",
                    layer.id
                )));
            }
            if !layer.x.is_finite()
                || !layer.y.is_finite()
                || !layer.w.is_finite()
                || !layer.h.is_finite()
            {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" has non-finite geometry",
                    layer.id
                )));
            }
            if layer.w <= 0.0 || layer.h <= 0.0 {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" has non-positive size",
                    layer.id
                )));
            }
            if !layer.opacity.is_finite() || !(0.0..=1.0).contains(&layer.opacity) {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" opacity must be in [0, 1]",
                    layer.id
                )));
            }
            if !layer.fill_opacity.is_finite() || !(0.0..=1.0).contains(&layer.fill_opacity) {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" fill_opacity must be in [0, 1]",
                    layer.id
                )));
            }
            layer.transform.validate().map_err(|error| {
                UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
            })?;
            if layer.kind != LayerKind::Group && !layer.children.is_empty() {
                return Err(UdeError::InvalidDocument(format!(
                    "layer \"{}\" carries children but is not a group",
                    layer.id
                )));
            }
            if layer.kind == LayerKind::Precomp {
                let precomp_id = layer.precomp_id.as_deref().ok_or_else(|| {
                    UdeError::InvalidDocument(format!(
                        "precomp layer \"{}\" has no precomp_id",
                        layer.id
                    ))
                })?;
                if !self.precomps.contains_key(precomp_id) {
                    return Err(UdeError::InvalidDocument(format!(
                        "unknown precomp \"{precomp_id}\""
                    )));
                }
            }
            layer
                .timing
                .validate(self.composition.duration.frames)
                .map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            validate_content(
                layer.kind,
                layer.fill.as_deref(),
                layer.text.as_ref(),
                layer.image.as_ref(),
                layer.video.as_ref(),
                layer.particle.as_ref(),
                layer.path.as_ref(),
                layer.scene3d.as_ref(),
            )
            .map_err(|error| {
                UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
            })?;
            if let Some(mask) = &layer.mask {
                mask.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            }
            let mut last_mask_frame = None;
            for key in &layer.mask_keys {
                if key.frame >= self.composition.duration.frames {
                    return Err(UdeError::InvalidDocument(format!(
                        "layer \"{}\" mask keyframe {} is outside duration {}",
                        layer.id, key.frame, self.composition.duration.frames
                    )));
                }
                if last_mask_frame.is_some_and(|frame| key.frame <= frame) {
                    return Err(UdeError::InvalidDocument(format!(
                        "layer \"{}\" mask keyframes must be sorted and unique",
                        layer.id
                    )));
                }
                key.mask.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
                last_mask_frame = Some(key.frame);
            }
            for effect in &layer.effects {
                effect.validate().map_err(|error| {
                    UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                })?;
            }
            for (property, track) in &layer.keyframes {
                validate_track(property, track, self.composition.duration.frames).map_err(
                    |error| UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id)),
                )?;
                self.validate_keyframe_property(&layer.id, property)
                    .map_err(|error| {
                        UdeError::InvalidDocument(format!("layer \"{}\": {error}", layer.id))
                    })?;
            }
        }
        Ok(())
    }

    /// Serialise as pretty JSON.
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

impl Document {
    pub(crate) fn canonicalize_vectors(&mut self) {
        fn walk(layers: &mut [Layer]) {
            for layer in layers {
                if let Some(path) = layer.path.as_mut() { inherit_subpath_paint(path); }
                walk(&mut layer.children);
            }
        }
        walk(&mut self.composition.layers);
        for composition in self.precomps.values_mut() { walk(&mut composition.layers); }
    }
}

