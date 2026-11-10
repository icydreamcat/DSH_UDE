//! Minimal layered PSD writer.
//!
//! The layout follows the old engine's writer, which is deliberately built from
//! self-contained byte payloads: every length field is emitted next to the data
//! it measures, never from a running offset.

use ude_core::{BlendMode, Result, UdeError};

/// One raster layer in the PSD.
#[derive(Debug, Clone)]
pub struct PsdLayerInput {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub opacity: f32,
    pub visible: bool,
    pub blend: BlendMode,
}

/// Write an 8-bit RGB PSD with per-layer RGBA channels and a merged composite.
pub fn write_psd(
    width: u32,
    height: u32,
    layers: &[PsdLayerInput],
    composite: &[u8],
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(UdeError::Encode("PSD canvas must be positive".to_string()));
    }
    if width > 30_000 || height > 30_000 {
        return Err(UdeError::Encode(format!(
            "PSD max side is 30000, got {width}x{height}"
        )));
    }
    let expected_rgba = width as usize * height as usize * 4;
    let composite_owned;
    let composite = if composite.len() == expected_rgba {
        composite
    } else if composite.len() == expected_rgba / 4 * 3 {
        let mut rgba = Vec::with_capacity(expected_rgba);
        for pixel in composite.chunks_exact(3) {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        composite_owned = rgba;
        &composite_owned
    } else {
        return Err(UdeError::Encode(format!(
            "PSD composite buffer does not match canvas: expected {} bytes ({}x{} RGBA), got {}",
            expected_rgba, width, height, composite.len()
        )));
    };
    if layers.len() > u16::MAX as usize {
        return Err(UdeError::Encode(
            "PSD layer count exceeds 65535".to_string(),
        ));
    }

    let header = cat(&[
        b"8BPS".to_vec(),
        be(1, 2),
        vec![0; 6],
        be(3, 2),
        be(height, 4),
        be(width, 4),
        be(8, 2),
        be(3, 2),
    ]);

    let color_mode = be(0, 4);
    let resolution_info = cat(&[
        be(300 * 65536, 4),
        be(1, 2),
        be(1, 2),
        be(300 * 65536, 4),
        be(1, 2),
        be(1, 2),
    ]);
    let version_info = cat(&[
        be(1, 4),
        vec![1],
        unicode_string("UDE Universal Design Engine"),
        unicode_string("Adobe Photoshop"),
        be(1, 4),
    ]);
    let resource_blocks = cat(&[
        image_resource(1005, &resolution_info),
        image_resource(1057, &version_info),
    ]);
    let resources = cat(&[be(resource_blocks.len() as u32, 4), resource_blocks]);

    let mut record_parts: Vec<Vec<u8>> = vec![be(layers.len() as u32, 2)];
    let mut channel_data_parts: Vec<Vec<u8>> = Vec::new();

    for (index, layer) in layers.iter().enumerate() {
        if layer.width == 0 || layer.height == 0 {
            return Err(UdeError::Encode("PSD layer has zero size".to_string()));
        }
        let expected = layer.width as usize * layer.height as usize * 4;
        if layer.rgba.len() != expected {
            return Err(UdeError::Encode(format!(
                "PSD layer \"{}\" buffer does not match {}x{}",
                layer.name, layer.width, layer.height
            )));
        }

        let channels = [
            channel(&layer.rgba, layer.width, layer.height, 3),
            channel(&layer.rgba, layer.width, layer.height, 0),
            channel(&layer.rgba, layer.width, layer.height, 1),
            channel(&layer.rgba, layer.width, layer.height, 2),
        ];
        let ids = [0xffffu16, 0, 1, 2];
        let mut headers: Vec<Vec<u8>> = Vec::new();
        for (channel, id) in channels.iter().zip(ids) {
            let packed = pack_channel(channel, layer.width, layer.height, false);
            let row_bytes = if packed.rle {
                packed.row_lengths.as_ref().map_or(0, |rows| rows.len() * 2)
            } else {
                0
            };
            let data_len = 2 + row_bytes + packed.body.len();
            headers.push(cat(&[be(id as u32, 2), be(data_len as u32, 4)]));
            let mut data = cat(&[be(if packed.rle { 1 } else { 0 }, 2)]);
            if let Some(rows) = &packed.row_lengths {
                for row in rows {
                    data = cat(&[data, be(*row as u32, 2)]);
                }
            }
            data = cat(&[data, packed.body]);
            channel_data_parts.push(data);
        }

        let name = truncate_name(&layer.name);
        let layer_name = layer_pascal(&name);
        let lyid = 1000 + index as u32 + 1;
        let additional = cat(&[
            additional_info(b"luni", &unicode_string(&name)),
            additional_info(b"lyid", &be(lyid, 4)),
        ]);
        let extra = cat(&[
            be(0, 4), // layer mask
            be(0, 4), // blending ranges
            layer_name,
            additional,
        ]);
        let flags = if layer.visible { 0u8 } else { 0x02u8 };
        let opacity = (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let record = cat(&[
            be(layer.y as u32, 4),
            be(layer.x as u32, 4),
            be((layer.y + layer.height as i32) as u32, 4),
            be((layer.x + layer.width as i32) as u32, 4),
            be(4, 2),
            cat(&headers),
            b"8BIM".to_vec(),
            blend_key(layer.blend).to_vec(),
            vec![opacity, 0, flags, 0],
            be(extra.len() as u32, 4),
            extra,
        ]);
        record_parts.push(record);
    }

    let channel_data = cat(&channel_data_parts);
    let mut layer_info_payload = cat(&record_parts);
    layer_info_payload = cat(&[layer_info_payload, channel_data]);
    let layer_info_section = cat(&[be(layer_info_payload.len() as u32, 4), layer_info_payload]);
    let layer_and_mask_payload = cat(&[layer_info_section, be(0, 4)]);
    let layer_and_mask = cat(&[
        be(layer_and_mask_payload.len() as u32, 4),
        layer_and_mask_payload,
    ]);

    let composite_channels = [
        channel(composite, width, height, 0),
        channel(composite, width, height, 1),
        channel(composite, width, height, 2),
    ];
    let mut composite_parts = vec![be(1, 2)];
    let mut composite_bodies = Vec::new();
    for channel in &composite_channels {
        let packed = pack_channel(channel, width, height, true);
        let rows = packed.row_lengths.as_deref().unwrap_or(&[]);
        for row in rows {
            composite_parts.push(be(*row as u32, 2));
        }
        composite_bodies.push(packed.body);
    }
    composite_parts.extend(composite_bodies);
    let composite = cat(&composite_parts);

    Ok(cat(&[
        header,
        color_mode,
        resources,
        layer_and_mask,
        composite,
    ]))
}

struct PackedChannel {
    body: Vec<u8>,
    row_lengths: Option<Vec<u16>>,
    rle: bool,
}

fn pack_channel(source: &[u8], width: u32, height: u32, force_rle: bool) -> PackedChannel {
    if width == 0 || height == 0 {
        return PackedChannel {
            body: Vec::new(),
            row_lengths: None,
            rle: false,
        };
    }
    let mut rows = Vec::with_capacity(height as usize);
    let mut lengths = Vec::with_capacity(height as usize);
    for y in 0..height {
        let start = y as usize * width as usize;
        let end = start + width as usize;
        let packed = pack_row(&source[start..end]);
        lengths.push(packed.len().min(u16::MAX as usize) as u16);
        rows.push(packed);
    }
    let packed_total: usize = rows.iter().map(Vec::len).sum();
    if !force_rle && packed_total >= source.len() {
        return PackedChannel {
            body: source.to_vec(),
            row_lengths: None,
            rle: false,
        };
    }
    let mut body = Vec::with_capacity(packed_total);
    for row in rows {
        body.extend_from_slice(&row);
    }
    PackedChannel {
        body,
        row_lengths: Some(lengths),
        rle: true,
    }
}

fn pack_row(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let n = row.len();
    let mut i = 0;
    while i < n {
        let mut run = 1;
        while i + run < n && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run > 1 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let mut literal = 1;
        while i + literal < n && literal < 128 {
            let triple = i + literal + 2 < n
                && row[i + literal] == row[i + literal + 1]
                && row[i + literal] == row[i + literal + 2];
            if triple {
                break;
            }
            literal += 1;
        }
        out.push((literal - 1) as u8);
        out.extend_from_slice(&row[i..i + literal]);
        i += literal;
    }
    out
}

fn channel(rgba: &[u8], width: u32, height: u32, offset: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width as usize * height as usize);
    for pixel in 0..(width as usize * height as usize) {
        out.push(rgba[pixel * 4 + offset]);
    }
    out
}

fn blend_key(mode: BlendMode) -> [u8; 4] {
    match mode {
        BlendMode::Normal => *b"norm",
        BlendMode::Multiply => *b"mul ",
        BlendMode::Screen => *b"scrn",
        BlendMode::Overlay => *b"over",
        BlendMode::Darken => *b"dark",
        BlendMode::Lighten => *b"lite",
        BlendMode::ColorDodge => *b"div ",
        BlendMode::ColorBurn => *b"idiv",
        BlendMode::HardLight => *b"hLit",
        BlendMode::SoftLight => *b"sLit",
        BlendMode::Difference => *b"diff",
        BlendMode::Exclusion => *b"smud",
        BlendMode::Hue => *b"hue ",
        BlendMode::Saturation => *b"sat ",
        BlendMode::Color => *b"colr",
        BlendMode::Luminosity => *b"lum ",
        BlendMode::Add => *b"lddg",
    }
}

fn truncate_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if out.len() + ch.len_utf8() > 255 {
            break;
        }
        out.push(ch);
    }
    out
}

fn be(value: u32, width: usize) -> Vec<u8> {
    let mut out = vec![0u8; width];
    let mut value = value as u64;
    for byte in out.iter_mut().rev() {
        *byte = (value & 0xff) as u8;
        value >>= 8;
    }
    out
}

fn pascal(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(1 + bytes.len() + 1);
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    out
}

/// Layer-record names are Pascal strings padded to a multiple of 4 bytes.
fn layer_pascal(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(1 + bytes.len() + 3);
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out
}

fn unicode_string(value: &str) -> Vec<u8> {
    let mut units: Vec<u16> = Vec::new();
    for ch in value.chars() {
        let code = ch as u32;
        if code > 0xffff {
            let offset = code - 0x10000;
            units.push(0xd800 + (offset >> 10) as u16);
            units.push(0xdc00 + (offset & 0x3ff) as u16);
        } else {
            units.push(code as u16);
        }
    }
    let mut out = be(units.len() as u32, 4);
    for unit in units {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

fn additional_info(key: &[u8; 4], data: &[u8]) -> Vec<u8> {
    cat(&[
        b"8BIM".to_vec(),
        key.to_vec(),
        be(data.len() as u32, 4),
        data.to_vec(),
    ])
}

fn image_resource(id: u16, data: &[u8]) -> Vec<u8> {
    let mut block = cat(&[
        b"8BIM".to_vec(),
        be(id as u32, 2),
        pascal(""),
        be(data.len() as u32, 4),
        data.to_vec(),
    ]);
    if !block.len().is_multiple_of(2) {
        block.push(0);
    }
    block
}

fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
    let total: usize = parts.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_minimal_psd_header_and_layers() {
        let layer = PsdLayerInput {
            name: "Layer 1".into(),
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
            opacity: 0.8,
            visible: true,
            blend: BlendMode::Multiply,
        };
        let bytes = write_psd(
            2,
            2,
            &[layer],
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
        .unwrap();
        assert_eq!(&bytes[0..4], b"8BPS");
        assert_eq!(&bytes[12..14], &[0, 3]);
        assert_eq!(&bytes[14..18], &[0, 0, 0, 2]);
        assert_eq!(&bytes[18..22], &[0, 0, 0, 2]);
    }

    #[test]
    fn packbits_roundtrip_signature() {
        let packed = pack_channel(&[0; 16], 4, 4, true);
        assert!(packed.rle);
        assert_eq!(packed.row_lengths.as_ref().unwrap().len(), 4);
    }

    #[test]
    fn psd_readback_with_psd_crate() {
        let layer = PsdLayerInput {
            name: "Plate".into(),
            x: 1,
            y: 1,
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
            opacity: 0.75,
            visible: true,
            blend: BlendMode::Screen,
        };
        let composite = vec![255; 8 * 8 * 4];
        let bytes = write_psd(8, 8, &[layer], &composite).unwrap();
        let psd = psd::Psd::from_bytes(&bytes).expect("psd readback");
        assert_eq!(psd.width(), 8);
        assert_eq!(psd.height(), 8);
        assert_eq!(psd.layers().len(), 1);
        let read = &psd.layers()[0];
        assert_eq!(read.name(), "Plate");
        assert_eq!((read.width(), read.height()), (2, 2));
        assert!((read.opacity() as i32 - 191).abs() <= 1);
    }

    #[test]
    fn accepts_rgb_composite_buffer() {
        let layer = PsdLayerInput {
            name: "rgb".into(), x: 0, y: 0, width: 2, height: 2,
            rgba: vec![255; 2 * 2 * 4], opacity: 1.0, visible: true, blend: BlendMode::Normal,
        };
        let composite = vec![128u8; 2 * 2 * 3];
        let bytes = write_psd(2, 2, &[layer], &composite).expect("rgb composite");
        assert_eq!(&bytes[0..4], b"8BPS");
    }
}
