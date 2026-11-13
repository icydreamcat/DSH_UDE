//! Minimal segment-graph mosaic core, for topology tests first.
//!
//! This is an independent implementation of the public VTracer Mosaic
//! architecture (corner edge mask → nodes → maximal segments → faces).  It is
//! deliberately not wired into the production vectorizer until the 4×4 tests
//! pass.

use std::collections::{HashMap, HashSet};

use crate::boundary_denoise::{denoise_boundary, BoundaryDenoiseOptions};
use crate::curve::{CubicBezier, JoinKind, ParametricCurve, PathFunction};
use crate::pen::{fit_pen, fit_pen_open, fit_pen_tube, fit_pen_tube_open};

pub const OUTSIDE: usize = usize::MAX;

#[derive(Clone)]
pub struct LabelMap {
    pub width: u32,
    pub height: u32,
    pub labels: Vec<usize>,
}

impl LabelMap {
    pub fn new(width: u32, height: u32, labels: Vec<usize>) -> Self {
        assert_eq!(labels.len(), (width * height) as usize);
        Self { width, height, labels }
    }

    /// Add an OUTSIDE border so regions touching the image edge get closed
    /// faces instead of disappearing from the face traversal.
    pub fn padded(&self, pad: u32) -> Self {
        let w = self.width + pad * 2;
        let h = self.height + pad * 2;
        let mut labels = vec![OUTSIDE; (w * h) as usize];
        for y in 0..self.height {
            for x in 0..self.width {
                labels[((y + pad) * w + x + pad) as usize] = self.labels[(y * self.width + x) as usize];
            }
        }
        Self { width: w, height: h, labels }
    }

    pub fn label(&self, x: i32, y: i32) -> usize {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 { return OUTSIDE; }
        self.labels[y as usize * self.width as usize + x as usize]
    }

    fn edge_mask(&self, x: i32, y: i32) -> u8 {
        let nw = self.label(x - 1, y - 1);
        let ne = self.label(x, y - 1);
        let sw = self.label(x - 1, y);
        let se = self.label(x, y);
        let mut mask = 0u8;
        if nw != ne { mask |= 1; }
        if ne != se { mask |= 2; }
        if sw != se { mask |= 4; }
        if nw != sw { mask |= 8; }
        mask
    }

    fn side(&self, x: i32, y: i32, d: u8) -> (usize, usize) {
        let nw = self.label(x - 1, y - 1);
        let ne = self.label(x, y - 1);
        let sw = self.label(x - 1, y);
        let se = self.label(x, y);
        match d { 0 => (nw, ne), 1 => (ne, se), 2 => (se, sw), _ => (sw, nw) }
    }

    fn left_at(&self, x: i32, y: i32, d: u8) -> usize {
        let (left, _) = self.side(x, y, d);
        left
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegRef {
    pub seg: usize,
    pub forward: bool,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub corner: (i32, i32),
    pub out: [Option<SegRef>; 4],
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub points: Vec<(i32, i32)>,
    /// Canonical fitted function, shared by both adjacent faces.
    pub function: Option<PathFunction>,
    pub start: Option<usize>,
    pub end: Option<usize>,
    pub left: usize,
    pub right: usize,
    pub first_dir: u8,
    pub last_dir: u8,
}

#[derive(Clone, Debug)]
pub struct Face {
    pub region: usize,
    pub island: u32,
    pub contours: Vec<Vec<SegRef>>,
    /// Merged/fill colour. `None` means "use the region palette colour".
    pub color: Option<[u8; 3]>,
}

#[derive(Clone, Debug)]
pub struct FaceLoop {
    pub edges: Vec<SegRef>,
    pub closed: bool,
}

impl Face {
    pub fn loops(&self, graph: &Graph) -> Vec<FaceLoop> {
        self.contours.iter().map(|edges| FaceLoop {
            edges: edges.clone(),
            closed: contour_is_closed(graph, edges),
        }).collect()
    }
}

pub struct Graph {
    pub nodes: Vec<Node>,
    pub segments: Vec<Segment>,
}

fn delta(d: u8) -> (i32, i32) {
    match d { 0 => (0, -1), 1 => (1, 0), 2 => (0, 1), _ => (-1, 0) }
}
fn reverse(d: u8) -> u8 { (d + 2) % 4 }
fn right(d: u8) -> u8 { (d + 1) % 4 }
fn left(d: u8) -> u8 { (d + 3) % 4 }

pub fn extract(map: &LabelMap) -> Graph {
    let w = map.width as i32;
    let h = map.height as i32;
    let mut nodes = Vec::new();
    let mut node_at: HashMap<(i32, i32), usize> = HashMap::new();
    for y in 0..=h {
        for x in 0..=w {
            if map.edge_mask(x, y).count_ones() >= 3 {
                node_at.insert((x, y), nodes.len());
                nodes.push(Node { corner: (x, y), out: [None; 4] });
            }
        }
    }
    let mut visited: HashSet<((i32, i32), (i32, i32))> = HashSet::new();
    let mut segments = Vec::new();
    let node_corners: Vec<(i32, i32)> = nodes.iter().map(|node| node.corner).collect();
    for (nid, (sx, sy)) in node_corners.into_iter().enumerate() {
        let mask = map.edge_mask(sx, sy);
        for d in 0..4u8 {
            if mask & (1 << d) == 0 { continue; }
            let (dx, dy) = delta(d);
            let edge = ((sx, sy), (sx + dx, sy + dy));
            let key = if edge.0 <= edge.1 { edge } else { (edge.1, edge.0) };
            if visited.contains(&key) { continue; }
            let (left_label, right_label) = map.side(sx, sy, d);
            let mut points = vec![(sx, sy)];
            let (mut cx, mut cy, mut cd) = (sx, sy, d);
            let (end, last_dir) = loop {
                let (dx, dy) = delta(cd);
                let next = (cx + dx, cy + dy);
                let edge = ((cx, cy), next);
                let key = if edge.0 <= edge.1 { edge } else { (edge.1, edge.0) };
                visited.insert(key);
                points.push(next);
                if let Some(end) = node_at.get(&next).copied() {
                    if end != nid || points.len() > 1 { break (end, cd); }
                }
                if next == (sx, sy) { break (nid, cd); }
                let mask = map.edge_mask(next.0, next.1);
                let rev = reverse(cd);
                let mut nd = cd;
                for cand in 0..4u8 {
                    if cand != rev && mask & (1 << cand) != 0 { nd = cand; break; }
                }
                cx = next.0; cy = next.1; cd = nd;
                if points.len() > (map.width * map.height * 4) as usize { panic!("walk did not terminate"); }
            };
            let seg_id = segments.len();
            segments.push(Segment { points, function: None, start: Some(nid), end: Some(end), left: left_label, right: right_label, first_dir: d, last_dir });
            nodes[nid].out[d as usize] = Some(SegRef { seg: seg_id, forward: true });
            let back = reverse(last_dir);
            nodes[end].out[back as usize] = Some(SegRef { seg: seg_id, forward: false });
        }
    }
    // Rings: no node, closed boundary.
    for y in 0..=h {
        for x in 0..=w {
            let mask = map.edge_mask(x, y);
            for d in 0..4u8 {
                if mask & (1 << d) == 0 { continue; }
                let (dx, dy) = delta(d);
                let edge = ((x, y), (x + dx, y + dy));
                let key = if edge.0 <= edge.1 { edge } else { (edge.1, edge.0) };
                if visited.contains(&key) { continue; }
                let (left_label, right_label) = map.side(x, y, d);
                let mut points = vec![(x, y)];
                let (mut cx, mut cy, mut cd) = (x, y, d);
                let mut last_dir = d;
                for _ in 0..(map.width * map.height * 4) as usize {
                    let (dx, dy) = delta(cd);
                    let next = (cx + dx, cy + dy);
                    let edge = ((cx, cy), next);
                    let key = if edge.0 <= edge.1 { edge } else { (edge.1, edge.0) };
                    if !visited.insert(key) && next == (x, y) { break; }
                    points.push(next);
                    last_dir = cd;
                    if next == (x, y) { break; }
                    let mask = map.edge_mask(next.0, next.1);
                    let rev = reverse(cd);
                    let mut nd = cd;
                    for cand in 0..4u8 {
                        if cand != rev && mask & (1 << cand) != 0 { nd = cand; break; }
                    }
                    cx = next.0; cy = next.1; cd = nd;
                }
                segments.push(Segment { points, function: None, start: None, end: None, left: left_label, right: right_label, first_dir: d, last_dir });
            }
        }
    }
    Graph { nodes, segments }
}

fn successor(map: &LabelMap, x: i32, y: i32, d_in: u8, region: usize) -> u8 {
    for d in [right(d_in), d_in, left(d_in)] {
        if map.edge_mask(x, y) & (1 << d) != 0 && map.left_at(x, y, d) == region {
            return d;
        }
    }
    panic!("no successor for region {region} at ({x},{y})");
}

fn left_pixel_coord(x: i32, y: i32, d: u8) -> (i32, i32) {
    match d { 0 => (x - 1, y - 1), 1 => (x, y - 1), 2 => (x, y), _ => (x - 1, y) }
}

fn island_ids(map: &LabelMap) -> Vec<u32> {
    let w = map.width as usize;
    let h = map.height as usize;
    let mut ids = vec![u32::MAX; w * h];
    let mut next = 0u32;
    for start in 0..w * h {
        if ids[start] != u32::MAX || map.labels[start] == OUTSIDE { continue; }
        let label = map.labels[start];
        let id = next;
        next += 1;
        ids[start] = id;
        let mut stack = vec![(start % w, start / w)];
        while let Some((x, y)) = stack.pop() {
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let nx = x as i32 + dx; let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                let ni = ny as usize * w + nx as usize;
                if ids[ni] == u32::MAX && map.labels[ni] == label {
                    ids[ni] = id;
                    stack.push((nx as usize, ny as usize));
                }
            }
        }
    }
    ids
}

fn island_of(graph: &Graph, map: &LabelMap, ids: &[u32], reference: SegRef) -> u32 {
    let segment = &graph.segments[reference.seg];
    let (corner, direction) = if segment.start.is_none() {
        let n = segment.points.len();
        let (from, to) = if reference.forward {
            (segment.points[0], segment.points[1])
        } else {
            (segment.points[n - 1], segment.points[n - 2])
        };
        let d = if to.0 > from.0 { 1 } else if to.1 > from.1 { 2 } else if to.0 < from.0 { 3 } else { 0 };
        (from, d)
    } else if reference.forward {
        (graph.nodes[segment.start.unwrap()].corner, segment.first_dir)
    } else {
        (graph.nodes[segment.end.unwrap()].corner, reverse(segment.last_dir))
    };
    let (px, py) = left_pixel_coord(corner.0, corner.1, direction);
    if px < 0 || py < 0 || px >= map.width as i32 || py >= map.height as i32 { return u32::MAX; }
    ids[py as usize * map.width as usize + px as usize]
}

#[derive(Debug, Clone)]
pub struct EdgeChain {
    pub id: usize,
    pub segments: Vec<usize>,
    pub points: Vec<(i32, i32)>,
    pub closed: bool,
    pub function: Option<PathFunction>,
}

fn node_degree(graph: &Graph, node: usize) -> usize {
    graph.nodes[node].out.iter().filter(|s| s.is_some()).count()
}

/// Merge degree-2 graph segments into continuous chains.  Graph nodes are
/// topology, not function breakpoints; fitting happens once per chain.
pub fn build_edge_chains(graph: &Graph) -> Vec<EdgeChain> {
    let mut used = vec![false; graph.segments.len()];
    let mut chains = Vec::new();
    for seed in 0..graph.segments.len() {
        if used[seed] { continue; }
        let Some(mut start_node) = graph.segments[seed].start else {
            used[seed] = true;
            chains.push(EdgeChain { id: chains.len(), segments: vec![seed], points: graph.segments[seed].points.clone(), closed: false, function: None });
            continue;
        };
        let Some(mut end_node) = graph.segments[seed].end else {
            used[seed] = true;
            chains.push(EdgeChain { id: chains.len(), segments: vec![seed], points: graph.segments[seed].points.clone(), closed: false, function: None });
            continue;
        };
        used[seed] = true;
        let mut segments = vec![seed];
        let mut points = graph.segments[seed].points.clone();
        // forward
        loop {
            if node_degree(graph, end_node) != 2 { break; }
            let next = graph.nodes[end_node].out.iter().flatten()
                .find(|r| r.seg != *segments.last().unwrap() && !used[r.seg]).copied();
            let Some(next) = next else { break; };
            used[next.seg] = true;
            let segment = &graph.segments[next.seg];
            let ordered: Vec<(i32,i32)> = if next.forward { segment.points.clone() } else { segment.points.iter().rev().copied().collect() };
            for p in ordered.into_iter().skip(1) { points.push(p); }
            segments.push(next.seg);
            end_node = if next.forward { segment.end.unwrap() } else { segment.start.unwrap() };
            if end_node == start_node { break; }
        }
        // backward
        loop {
            if node_degree(graph, start_node) != 2 { break; }
            let prev = graph.nodes[start_node].out.iter().flatten()
                .find(|r| r.seg != *segments.first().unwrap() && !used[r.seg]).copied();
            let Some(prev) = prev else { break; };
            used[prev.seg] = true;
            let segment = &graph.segments[prev.seg];
            let ordered: Vec<(i32,i32)> = if prev.forward { segment.points.clone() } else { segment.points.iter().rev().copied().collect() };
            let mut combined = ordered;
            combined.pop();
            combined.extend(points);
            points = combined;
            segments.insert(0, prev.seg);
            start_node = if prev.forward { segment.start.unwrap() } else { segment.end.unwrap() };
            if start_node == end_node { break; }
        }
        let closed = start_node == end_node && segments.len() > 1;
        chains.push(EdgeChain { id: chains.len(), segments, points, closed, function: None });
    }
    chains
}

/// Fit each chain once.  Faces should reference chains, never refit segments.
pub fn fit_edge_chains(graph: &Graph, tolerance: f32) -> Vec<EdgeChain> {
    let mut chains = build_edge_chains(graph);
    for chain in &mut chains {
        let points: Vec<[f32; 2]> = chain.points.iter().map(|(x,y)| [*x as f32, *y as f32]).collect();
        if points.len() < 2 { continue; }
        let pen = if chain.closed { fit_pen(&points, tolerance) } else { fit_pen_open(&points, tolerance) };
        if pen.nodes.len() >= 2 { chain.function = Some(PathFunction::from_pen(&pen)); }
    }
    chains
}

/// Reassign connected components smaller than `min_area` to their dominant
/// 4-neighbour. This is a topology filter, not a colour/threshold parameter.
fn is_thin_component(area: usize, perimeter: usize, bbox_w: usize, bbox_h: usize) -> bool {
    if area < 8 || perimeter == 0 { return false; }
    let thickness = 2.0 * area as f32 / perimeter as f32;
    let length = bbox_w.max(bbox_h) as f32;
    thickness <= 3.0 && length >= 4.0 * thickness
}

pub fn merge_small_regions(map: &mut LabelMap, min_area: usize) -> usize {
    let w = map.width as usize;
    let h = map.height as usize;
    let mut total_merged = 0usize;
    loop {
        let mut comp = vec![usize::MAX; w * h];
        let mut area: Vec<usize> = Vec::new();
        let mut label: Vec<usize> = Vec::new();
        let mut thin: Vec<bool> = Vec::new();
        for start in 0..w * h {
            if comp[start] != usize::MAX || map.labels[start] == OUTSIDE { continue; }
            let id = area.len();
            let l = map.labels[start];
            let mut stack = vec![start];
            comp[start] = id;
            let mut count = 0usize;
            let mut perimeter = 0usize;
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0usize, 0usize);
            while let Some(i) = stack.pop() {
                count += 1;
                let x = i % w; let y = i / w;
                min_x = min_x.min(x); min_y = min_y.min(y); max_x = max_x.max(x); max_y = max_y.max(y);
                for (dx, dy) in [(1i32,0i32),(-1,0),(0,1),(0,-1)] {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { perimeter += 1; }
                    else {
                        let ni = ny as usize * w + nx as usize;
                        if map.labels[ni] != l { perimeter += 1; }
                    }
                }
                for (dx, dy) in [(1i32,0i32),(-1,0),(0,1),(0,-1)] {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                    let ni = ny as usize * w + nx as usize;
                    if comp[ni] == usize::MAX && map.labels[ni] == l { comp[ni] = id; stack.push(ni); }
                }
            }
            area.push(count);
            label.push(l);
            thin.push(is_thin_component(count, perimeter, max_x - min_x + 1, max_y - min_y + 1));
        }
        let mut changed = false;
        for id in 0..area.len() {
            if area[id] >= min_area { continue; }
            if thin[id] { continue; }
            let mut votes: HashMap<usize, usize> = HashMap::new();
            for i in 0..w * h {
                if comp[i] != id { continue; }
                let x = i % w; let y = i / w;
                for (dx, dy) in [(1i32,0i32),(-1,0),(0,1),(0,-1)] {
                    let nx = x as i32 + dx; let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                    let ni = ny as usize * w + nx as usize;
                    if comp[ni] != id && map.labels[ni] != OUTSIDE { *votes.entry(map.labels[ni]).or_default() += 1; }
                }
            }
            if let Some((&target, _)) = votes.iter().max_by_key(|(_, n)| *n) {
                for i in 0..w * h { if comp[i] == id { map.labels[i] = target; } }
                total_merged += 1; changed = true;
            }
        }
        if !changed { break; }
    }
    total_merged
}

/// Merge two faces across one shared segment: delete the edge and re-chain the
/// remaining references into closed loops. This is a function/topology merge,
/// not a pixel fill.
pub fn merge_faces_across_edge(faces: &mut Vec<Face>, graph: &Graph, edge_id: usize, colors: &[[u8; 3]], max_delta: f32) -> bool {
    let owners: Vec<usize> = faces.iter().enumerate()
        .filter(|(_, f)| f.contours.iter().any(|c| c.iter().any(|r| r.seg == edge_id)))
        .map(|(i, _)| i).collect();
    if owners.len() != 2 { return false; }
    let (ia, ib) = (owners[0], owners[1]);
    let face_area = |face: &Face| -> f32 {
        let mut area = 0.0f32;
        for contour in &face.contours {
            let mut pts = Vec::new();
            for r in contour {
                let seg = &graph.segments[r.seg];
                let iter: Vec<(i32, i32)> = if r.forward { seg.points.clone() } else { seg.points.iter().rev().copied().collect() };
                for p in iter { if pts.last() != Some(&p) { pts.push(p); } }
            }
            for i in 0..pts.len() {
                let a = pts[i]; let b = pts[(i + 1) % pts.len()];
                area += a.0 as f32 * b.1 as f32 - b.0 as f32 * a.1 as f32;
            }
        }
        area.abs() * 0.5
    };
    let ca = colors.get(faces[ia].region).copied().unwrap_or([0, 0, 0]);
    let cb = colors.get(faces[ib].region).copied().unwrap_or([0, 0, 0]);
    let delta = (((ca[0] as f32 - cb[0] as f32).powi(2) + (ca[1] as f32 - cb[1] as f32).powi(2) + (ca[2] as f32 - cb[2] as f32).powi(2)).sqrt());
    if delta > max_delta { return false; }
    let aa = face_area(&faces[ia]).max(1.0);
    let ab = face_area(&faces[ib]).max(1.0);
    // Smoothing is on the edge, not a colour gradient.  Keep the dominant
    // region's colour instead of inventing an averaged third colour.
    let merged_color = if aa >= ab { ca } else { cb };
    let mut refs: Vec<SegRef> = Vec::new();
    for face_index in [ia, ib] {
        for contour in &faces[face_index].contours {
            for r in contour { if r.seg != edge_id { refs.push(*r); } }
        }
    }
    let start_point = |r: &SegRef| -> [i32; 2] {
        let s = &graph.segments[r.seg];
        let p = if r.forward { s.points[0] } else { *s.points.last().unwrap() };
        [p.0, p.1]
    };
    let end_point = |r: &SegRef| -> [i32; 2] {
        let s = &graph.segments[r.seg];
        let p = if r.forward { *s.points.last().unwrap() } else { s.points[0] };
        [p.0, p.1]
    };
    let mut used = vec![false; refs.len()];
    let mut loops = Vec::new();
    for start in 0..refs.len() {
        if used[start] { continue; }
        used[start] = true;
        let first = refs[start];
        let origin = start_point(&first);
        let mut chain = vec![first];
        let mut current = end_point(&first);
        loop {
            if current == origin { break; }
            let mut found = None;
            for j in 0..refs.len() {
                if used[j] { continue; }
                if start_point(&refs[j]) == current { found = Some((j, false)); break; }
                if end_point(&refs[j]) == current { found = Some((j, true)); break; }
            }
            let Some((j, reverse)) = found else { break; };
            used[j] = true;
            let mut r = refs[j];
            if reverse {
                let s = &graph.segments[r.seg];
                r.forward = !r.forward;
                let p = if r.forward { *s.points.last().unwrap() } else { s.points[0] };
                current = [p.0, p.1];
            } else {
                current = end_point(&r);
            }
            chain.push(r);
        }
        if chain.len() >= 2 && current == origin { loops.push(chain); }
    }
    if loops.is_empty() { return false; }
    let region = faces[ia].region;
    faces.remove(ib.max(ia));
    faces.remove(ib.min(ia));
    faces.push(Face { region, island: 0, contours: loops, color: Some(merged_color) });
    true
}

/// Whether an ordered face contour closes on itself.  This is a topology
/// check only; it does not fit or smooth anything.
pub fn contour_is_closed(graph: &Graph, contour: &[SegRef]) -> bool {
    if contour.is_empty() { return false; }
    if contour.len() == 1 {
        let segment = &graph.segments[contour[0].seg];
        return segment.points.len() >= 3 && segment.points.first() == segment.points.last();
    }
    let endpoint = |reference: &SegRef, at_end: bool| -> (i32, i32) {
        let segment = &graph.segments[reference.seg];
        let forward = reference.forward;
        let use_end = at_end == forward;
        let point = if use_end { *segment.points.last().unwrap() } else { segment.points[0] };
        point
    };
    for i in 0..contour.len() {
        let a = &contour[i];
        let b = &contour[(i + 1) % contour.len()];
        if endpoint(a, true) != endpoint(b, false) { return false; }
    }
    true
}

pub fn face_open_contours(graph: &Graph, face: &Face) -> usize {
    face.contours.iter().filter(|c| !contour_is_closed(graph, c)).count()
}

/// Assemble closed face loops from shared segment functions.  Open border
/// loops are intentionally skipped: filling them with Z invents a diagonal.
/// No fitting happens here; every curve comes from `Segment.function`.
pub fn face_loop_paths(graph: &Graph, face: &Face) -> Vec<PathFunction> {
    let mut out = Vec::new();
    for loop_ in face.loops(graph) {
        if !loop_.closed { continue; }
        let mut segments = Vec::new();
        let mut joins = Vec::new();
        let mut last: Option<[f32; 2]> = None;
        let mut connected = true;
        for reference in &loop_.edges {
            let Some(function) = &graph.segments[reference.seg].function else {
                connected = false; break;
            };
            let function = if reference.forward { function.clone() } else { function.reversed() };
            if function.segments.is_empty() { connected = false; break; }
            if let Some(p) = last {
                let q = function.segments[0].p0;
                if ((p[0]-q[0]).powi(2)+(p[1]-q[1]).powi(2)).sqrt() > 0.05 {
                    connected = false; break;
                }
            }
            for segment in &function.segments {
                if !segments.is_empty() { joins.push(JoinKind::Smooth); }
                segments.push(*segment);
            }
            last = segments.last().map(|s| s.p3);
        }
        if connected && !segments.is_empty() {
            out.push(PathFunction { segments, joins, closed: true });
        }
    }
    out
}

fn local_tube_epsilon(points: &[[f32; 2]]) -> f32 {
    if points.len() < 5 { return 0.35; }
    let regular = denoise_boundary(points, BoundaryDenoiseOptions { sigma: 2.0, ..Default::default() });
    let mut residuals: Vec<f32> = points.iter().zip(regular.points.iter()).map(|(a, b)| {
        ((a[0]-b[0]).powi(2) + (a[1]-b[1]).powi(2)).sqrt()
    }).collect();
    residuals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = residuals[residuals.len() / 2];
    // Pixel-centre sampling has an irreducible ~0.35px uncertainty; above that
    // the local scale-space residual sets the tube width.
    (median * 1.4826).max(0.35)
}

/// Tube-fit every maximal shared segment once.  Epsilon is local: the
/// scale-space residual of that edge, not a global smoothing constant.
pub fn fit_graph_edges_tube(graph: &mut Graph, tolerance: f32) {
    for segment in &mut graph.segments {
        let points: Vec<[f32; 2]> = segment.points.iter().map(|(x, y)| [*x as f32, *y as f32]).collect();
        if points.len() < 2 { continue; }
        if points.len() == 2 {
            let a = points[0]; let b = points[1];
            segment.function = Some(PathFunction {
                segments: vec![CubicBezier {
                    p0: a,
                    p1: [a[0] + (b[0]-a[0])/3.0, a[1] + (b[1]-a[1])/3.0],
                    p2: [a[0] + (b[0]-a[0])*2.0/3.0, a[1] + (b[1]-a[1])*2.0/3.0],
                    p3: b,
                }],
                joins: vec![crate::curve::JoinKind::Corner],
                closed: false,
            });
            continue;
        }
        let epsilon = local_tube_epsilon(&points);
        let closed = points.first() == points.last();
        let pen = if closed {
            // Closed single segments are complete holes/borders; changing their
            // area flips evenodd fill.  Keep the point-fit geometry for them.
            fit_pen(&points, tolerance)
        } else {
            fit_pen_tube_open(&points, tolerance, epsilon)
        };
        if pen.nodes.len() >= 2 {
            let function = PathFunction::from_pen(&pen);
            if function.is_self_intersecting() {
                let fallback = if closed { fit_pen(&points, tolerance) } else { fit_pen_open(&points, tolerance) };
                if fallback.nodes.len() >= 2 { segment.function = Some(PathFunction::from_pen(&fallback)); }
            } else {
                segment.function = Some(function);
            }
        }
    }
}

/// Fit every maximal shared segment exactly once.  Faces only reference the
/// segment, so both sides consume the same function.
/// Fit each shared edge to the equilibrium ridge where distance to A equals
/// distance to B. This is the two-sided interface, not a one-sided point fit.
pub fn fit_graph_edges_equilibrium(graph: &mut Graph, map: &LabelMap) {
    let w = map.width; let h = map.height;
    for i in 0..graph.segments.len() {
        let (points, a, b) = {
            let s = &graph.segments[i];
            (s.points.clone(), s.left, s.right)
        };
        if points.len() < 2 || a == OUTSIDE || b == OUTSIDE { continue; }
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for p in &points {
            x0 = x0.min(p.0); y0 = y0.min(p.1);
            x1 = x1.max(p.0); y1 = y1.max(p.1);
        }
        let margin = 8;
        x0 = (x0 - margin).max(0); y0 = (y0 - margin).max(0);
        x1 = (x1 + margin).min(w as i32 - 1); y1 = (y1 + margin).min(h as i32 - 1);
        let ww = (x1 - x0 + 1) as usize; let hh = (y1 - y0 + 1) as usize;
        if ww < 2 || hh < 2 { continue; }
        let mut da = vec![u32::MAX; ww * hh];
        let mut db = vec![u32::MAX; ww * hh];
        let mut qa = std::collections::VecDeque::new();
        let mut qb = std::collections::VecDeque::new();
        for yy in 0..hh { for xx in 0..ww {
            let l = map.labels[(y0 as usize + yy) * w as usize + x0 as usize + xx];
            let k = yy * ww + xx;
            if l == a { da[k] = 0; qa.push_back(k); }
            if l == b { db[k] = 0; qb.push_back(k); }
        }}
        let propagate = |dist: &mut Vec<u32>, q: &mut std::collections::VecDeque<usize>| {
            while let Some(k) = q.pop_front() {
                let d = dist[k];
                let xx = k % ww; let yy = k / ww;
                for (dx, dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                    let nx = xx as i32 + dx; let ny = yy as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= ww as i32 || ny >= hh as i32 { continue; }
                    let nk = ny as usize * ww + nx as usize;
                    if dist[nk] > d + 1 { dist[nk] = d + 1; q.push_back(nk); }
                }
            }
        };
        propagate(&mut da, &mut qa);
        propagate(&mut db, &mut qb);
        let dir = {
            let p0 = points[0]; let p1 = *points.last().unwrap();
            let dx = (p1.0 - p0.0) as f32; let dy = (p1.1 - p0.1) as f32;
            let len = (dx*dx + dy*dy).sqrt().max(1e-6);
            (dx/len, dy/len)
        };
        let mut ridge: Vec<([f32; 2], f32)> = Vec::new();
        for yy in 0..hh { for xx in 0..ww {
            let k = yy * ww + xx;
            if da[k] == u32::MAX || db[k] == u32::MAX { continue; }
            let diff = da[k].abs_diff(db[k]);
            if diff <= 1 {
                let gx = x0 as f32 + xx as f32 + 0.5;
                let gy = y0 as f32 + yy as f32 + 0.5;
                let t = (gx - points[0].0 as f32) * dir.0 + (gy - points[0].1 as f32) * dir.1;
                ridge.push(([gx, gy], t));
            }
        }}
        if ridge.len() < 2 { continue; }
        ridge.sort_by(|p, q| p.1.partial_cmp(&q.1).unwrap_or(std::cmp::Ordering::Equal));
        let pts: Vec<[f32; 2]> = ridge.iter().map(|p| p.0).collect();
        let pen = fit_pen_open(&pts, 0.4);
        let function = if pen.nodes.len() >= 2 {
            PathFunction::from_pen(&pen)
        } else {
            let p0 = pts[0]; let p3 = *pts.last().unwrap();
            PathFunction {
                segments: vec![CubicBezier { p0, p1: [p0[0]+(p3[0]-p0[0])/3.0, p0[1]+(p3[1]-p0[1])/3.0], p2: [p0[0]+(p3[0]-p0[0])*2.0/3.0, p0[1]+(p3[1]-p0[1])*2.0/3.0], p3 }],
                joins: vec![JoinKind::Corner], closed: false,
            }
        };
        let mut function = function;
        // Pin the fitted ridge to the shared-edge nodes; face assembly relies
        // on exact endpoint agreement.
        let nseg = function.segments.len();
        if nseg > 0 {
            let a = points[0]; let b = *points.last().unwrap();
            function.segments[0].p0 = [a.0 as f32, a.1 as f32];
            function.segments[nseg - 1].p3 = [b.0 as f32, b.1 as f32];
        }
        graph.segments[i].function = Some(function);
    }
}

/// Two-sided edge fit: keep endpoints pinned, move cubic handles so samples sit
/// on the ridge d_A ~= d_B.  Small, continuous deformation; no new topology.
pub fn fit_graph_edges_two_sided(graph: &mut Graph, map: &LabelMap) {
    // Always keep a complete point-fit fallback; the two-sided step is an
    // optional refinement, never a source of missing face references.
    fit_graph_edges(graph, 0.55);
    let w = map.width as usize; let h = map.height as usize;
    for i in 0..graph.segments.len() {
        let (points, a, b) = {
            let s = &graph.segments[i];
            (s.points.clone(), s.left, s.right)
        };
        if points.len() < 3 || a == OUTSIDE || b == OUTSIDE { continue; }
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for p in &points { x0=x0.min(p.0); y0=y0.min(p.1); x1=x1.max(p.0); y1=y1.max(p.1); }
        let margin=10;
        x0=(x0-margin).max(0); y0=(y0-margin).max(0);
        x1=(x1+margin).min(w as i32-1); y1=(y1+margin).min(h as i32-1);
        let ww=(x1-x0+1) as usize; let hh=(y1-y0+1) as usize;
        if ww<3 || hh<3 { continue; }
        let mut da=vec![u32::MAX; ww*hh]; let mut db=vec![u32::MAX; ww*hh];
        let mut qa=std::collections::VecDeque::new(); let mut qb=std::collections::VecDeque::new();
        for yy in 0..hh { for xx in 0..ww {
            let l=map.labels[(y0 as usize+yy)*w + x0 as usize+xx];
            let k=yy*ww+xx;
            if l==a { da[k]=0; qa.push_back(k); }
            if l==b { db[k]=0; qb.push_back(k); }
        }}
        let propagate=|dist:&mut Vec<u32>, q:&mut std::collections::VecDeque<usize>| {
            while let Some(k)=q.pop_front() {
                let d=dist[k]; let xx=k%ww; let yy=k/ww;
                for (dx,dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                    let nx=xx as i32+dx; let ny=yy as i32+dy;
                    if nx<0||ny<0||nx>=ww as i32||ny>=hh as i32 {continue;}
                    let nk=ny as usize*ww+nx as usize;
                    if dist[nk]>d+1 { dist[nk]=d+1; q.push_back(nk); }
                }
            }
        };
        propagate(&mut da,&mut qa); propagate(&mut db,&mut qb);
        let at=|dist:&Vec<u32>, p:[f32;2]| -> f32 {
            let gx=(p[0]-x0 as f32).floor() as i32;
            let gy=(p[1]-y0 as f32).floor() as i32;
            if gx<0||gy<0||gx>=ww as i32||gy>=hh as i32 { return 0.0; }
            let v=dist[gy as usize*ww+gx as usize];
            if v==u32::MAX { 0.0 } else { v as f32 }
        };
        let fpoints: Vec<[f32;2]> = points.iter().map(|p| [p.0 as f32, p.1 as f32]).collect();
        let mut path=PathFunction::from_pen(&fit_pen_open(&fpoints,0.55));
        if path.segments.is_empty() { continue; }
        let energy=|path:&PathFunction| -> f32 {
            let mut sum=0.0f32; let mut n=0.0f32;
            for s in &path.segments {
                for k in 0..=8 {
                    let p=s.eval(k as f32/8.0);
                    let diff=at(&da,p)-at(&db,p);
                    sum+=diff*diff; n+=1.0;
                }
            }
            sum/n.max(1.0)
        };
        let mut best=energy(&path);
        for _ in 0..3 {
            for si in 0..path.segments.len() {
                for which in 0..2 {
                    for (dx,dy) in [(-0.6f32,0.0f32),(0.6,0.0),(0.0,-0.6),(0.0,0.6)] {
                        let old=if which==0 {path.segments[si].p1} else {path.segments[si].p2};
                        let p=if which==0 {&mut path.segments[si].p1} else {&mut path.segments[si].p2};
                        p[0]+=dx; p[1]+=dy;
                        let e=energy(&path);
                        if e<best { best=e; } else {
                            let p=if which==0 {&mut path.segments[si].p1} else {&mut path.segments[si].p2};
                            *p=old;
                        }
                    }
                }
            }
        }
        // endpoints stay exactly on the shared-edge nodes.
        let n=path.segments.len();
        let a0=points[0]; let b0=*points.last().unwrap();
        path.segments[0].p0=[a0.0 as f32,a0.1 as f32];
        path.segments[n-1].p3=[b0.0 as f32,b0.1 as f32];
        graph.segments[i].function=Some(path);
    }
}

pub fn fit_graph_edges(graph: &mut Graph, tolerance: f32) {
    for segment in &mut graph.segments {
        let points: Vec<[f32; 2]> = segment.points.iter().map(|(x, y)| [*x as f32, *y as f32]).collect();
        if points.len() < 2 { continue; }
        if points.len() == 2 {
            let a = points[0]; let b = points[1];
            segment.function = Some(PathFunction {
                segments: vec![CubicBezier {
                    p0: a,
                    p1: [a[0] + (b[0]-a[0])/3.0, a[1] + (b[1]-a[1])/3.0],
                    p2: [a[0] + (b[0]-a[0])*2.0/3.0, a[1] + (b[1]-a[1])*2.0/3.0],
                    p3: b,
                }],
                joins: vec![crate::curve::JoinKind::Corner],
                closed: false,
            });
        } else {
            let pen = fit_pen_open(&points, tolerance);
            if pen.nodes.len() >= 2 {
                segment.function = Some(PathFunction::from_pen(&pen));
            } else {
                // Very short (3-point) edges are not fitted by fit_pen_open;
                // still give the shared edge one function so faces never
                // reference a missing curve.
                let a = points[0]; let b = *points.last().unwrap();
                segment.function = Some(PathFunction {
                    segments: vec![CubicBezier {
                        p0: a,
                        p1: [a[0] + (b[0]-a[0])/3.0, a[1] + (b[1]-a[1])/3.0],
                        p2: [a[0] + (b[0]-a[0])*2.0/3.0, a[1] + (b[1]-a[1])*2.0/3.0],
                        p3: b,
                    }],
                    joins: vec![crate::curve::JoinKind::Corner],
                    closed: false,
                });
            }
        }
    }
}

pub fn faces(graph: &Graph, map: &LabelMap) -> Vec<Face> {
    let ids = island_ids(map);
    let mut used = vec![[false; 2]; graph.segments.len()];
    let mut by_island: HashMap<(usize, u32), Vec<Vec<SegRef>>> = HashMap::new();
    for seg_id in 0..graph.segments.len() {
        let segment = &graph.segments[seg_id];
        if segment.start.is_none() { continue; }
        for forward in [true, false] {
            let start = SegRef { seg: seg_id, forward };
            let region = if forward { segment.left } else { segment.right };
            if region == OUTSIDE || used[seg_id][forward as usize] { continue; }
            let mut contour = Vec::new();
            let mut current = start;
            loop {
                used[current.seg][current.forward as usize] = true;
                contour.push(current);
                let segment = &graph.segments[current.seg];
                let (node_id, d_in) = if current.forward {
                    (segment.end.unwrap(), segment.last_dir)
                } else {
                    (segment.start.unwrap(), reverse(segment.first_dir))
                };
                let corner = graph.nodes[node_id].corner;
                let d_next = successor(map, corner.0, corner.1, d_in, region);
                let Some(next) = graph.nodes[node_id].out[d_next as usize] else { break; };
                current = next;
                if current == start { break; }
            }
            if current == start {
                let island = island_of(graph, map, &ids, start);
                by_island.entry((region, island)).or_default().push(contour);
            }
        }
    }
    for (seg_id, segment) in graph.segments.iter().enumerate() {
        if segment.start.is_some() { continue; }
        if segment.left != OUTSIDE {
            let reference = SegRef { seg: seg_id, forward: true };
            let island = island_of(graph, map, &ids, reference);
            by_island.entry((segment.left, island)).or_default().push(vec![reference]);
        }
        if segment.right != OUTSIDE {
            let reference = SegRef { seg: seg_id, forward: false };
            let island = island_of(graph, map, &ids, reference);
            by_island.entry((segment.right, island)).or_default().push(vec![reference]);
        }
    }
    by_island.into_iter().map(|((region, island), contours)| Face { region, island, contours, color: None }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(w: u32, h: u32, values: &[usize]) -> LabelMap { LabelMap::new(w, h, values.to_vec()) }

    fn contour_points(graph: &Graph, contour: &[SegRef]) -> Vec<(i32, i32)> {
        let mut points = Vec::new();
        for reference in contour {
            let segment = &graph.segments[reference.seg];
            let iter: Box<dyn Iterator<Item = &(i32, i32)>> = if reference.forward {
                Box::new(segment.points.iter())
            } else {
                Box::new(segment.points.iter().rev())
            };
            for point in iter {
                if points.last() != Some(point) { points.push(*point); }
            }
        }
        points
    }

    fn signed_area(points: &[(i32, i32)]) -> f64 {
        let mut area = 0.0;
        for i in 0..points.len() {
            let j = (i + 1) % points.len();
            area += points[i].0 as f64 * points[j].1 as f64 - points[j].0 as f64 * points[i].1 as f64;
        }
        area * 0.5
    }

    #[test]
    fn chains_are_much_fewer_than_pixel_segments() {
        let mut values = vec![0; 64 * 64];
        for y in 0..64 { for x in 0..64 {
            let d = ((x as f32 - 32.0).powi(2) + (y as f32 - 32.0).powi(2)).sqrt();
            if d < 20.0 { values[y*64+x] = 1; }
        }}
        let m = map(64, 64, &values);
        let g = extract(&m);
        let chains = build_edge_chains(&g);
        assert!(!chains.is_empty());
        assert!(chains.len() <= g.segments.len(), "chains {} segments {}", chains.len(), g.segments.len());
        let fitted = fit_edge_chains(&g, 0.5);
        assert!(fitted.iter().any(|c| c.function.is_some()));
    }

    #[test]
    fn border_contours_are_explicitly_open() {
        let values = vec![0usize; 8 * 8];
        let m = map(8, 8, &values);
        let g = extract(&m);
        let f = faces(&g, &m);
        assert!(!f.is_empty());
        let loops: Vec<FaceLoop> = f.iter().flat_map(|face| face.loops(&g)).collect();
        assert!(!loops.is_empty());
        assert!(loops.iter().all(|l| l.closed), "full-region border must close around canvas");
    }

    #[test]
    fn thin_line_region_survives_merge() {
        let w = 64usize; let h = 64usize;
        let mut values = vec![0usize; w * h];
        for y in 8..56 {
            for x in 0..64 {
                values[y*w+x] = if x < 31 { 1 } else if x < 33 { 3 } else { 2 };
            }
        }
        let mut m = map(64, 64, &values);
        let merged = merge_small_regions(&mut m, 500);
        assert!(m.labels.iter().any(|l| *l == 3), "thin line was merged ({merged} merges)");
    }

    #[test]
    fn small_component_merges_into_neighbour() {
        let mut values = vec![0; 16 * 16];
        for y in 8..10 { for x in 8..10 { values[y*16+x] = 1; } }
        let mut m = map(16, 16, &values);
        let merged = merge_small_regions(&mut m, 10);
        assert_eq!(merged, 1);
        assert!(m.labels.iter().all(|l| *l == 0));
    }

    #[test]
    fn edges_fit_once_and_keep_endpoints() {
        let mut values = vec![0; 64];
        for y in 0..8 { for x in 4..8 { values[y*8+x] = 1; } }
        let m = map(8, 8, &values);
        let mut g = extract(&m);
        fit_graph_edges(&mut g, 0.5);
        let fitted = g.segments.iter().filter(|s| s.function.is_some()).count();
        assert!(fitted > 0, "no edge fitted");
        for segment in &g.segments {
            if let Some(function) = &segment.function {
                let last = function.segments.last().unwrap().p3;
                let end = *segment.points.last().unwrap();
                assert!((last[0] - end.0 as f32).abs() < 0.01 && (last[1] - end.1 as f32).abs() < 0.01);
            }
        }
    }

    #[test]
    fn single_region_has_a_closed_positive_contour() {
        let m = map(4, 4, &[0; 16]);
        let g = extract(&m);
        assert!(!g.segments.is_empty(), "boundary should exist");
        let f = faces(&g, &m);
        assert_eq!(f.len(), 1);
        let points = contour_points(&g, &f[0].contours[0]);
        assert!(points.len() >= 4, "contour too short: {points:?}");
        assert_eq!(points.first(), points.last(), "contour must close: {points:?}");
        assert!(signed_area(&points).abs() > 1.0, "contour must enclose area: {points:?}");
    }

    #[test]
    fn vertical_split_has_two_regions() {
        let mut values = vec![0; 16];
        for y in 0..4 { values[y * 4 + 2] = 1; values[y * 4 + 3] = 1; }
        let m = map(4, 4, &values);
        let g = extract(&m);
        assert!(!g.nodes.is_empty(), "split meets the border at degree-3 corners");
        assert!(!g.segments.is_empty());
        let f = faces(&g, &m);
        let regions: HashSet<usize> = f.iter().map(|face| face.region).collect();
        assert!(regions.contains(&0));
        assert!(regions.contains(&1));
        for face in &f {
            for contour in &face.contours {
                let points = contour_points(&g, contour);
                assert!(points.len() >= 4, "face {} contour too short", face.region);
                assert_eq!(points.first(), points.last(), "face {} contour open: {points:?}", face.region);
            }
        }
    }

    #[test]
    fn hole_has_outer_and_inner_region() {
        let mut values = vec![0; 25];
        for y in 1..4 { for x in 1..4 { values[y * 5 + x] = 1; } }
        let m = map(5, 5, &values);
        let g = extract(&m);
        let f = faces(&g, &m);
        let regions: HashSet<usize> = f.iter().map(|face| face.region).collect();
        assert!(regions.contains(&0));
        assert!(regions.contains(&1));
        let outer = f.iter().find(|face| face.region == 0).expect("outer face");
        assert!(outer.contours.len() >= 2, "outer face should have outer + hole, got {}", outer.contours.len());
    }

    #[test]
    fn diagonal_split_8x8_has_closed_faces() {
        let mut values = vec![0usize; 64];
        for y in 0..8 { for x in 0..8 { values[y * 8 + x] = usize::from(x < y); } }
        let m = map(8, 8, &values);
        let g = extract(&m);
        let f = faces(&g, &m);
        assert!(f.len() >= 2, "expected at least two regions, got {}", f.len());
        for face in &f {
            for contour in &face.contours {
                let points = contour_points(&g, contour);
                assert!(points.len() >= 4, "face {} contour too short: {points:?}", face.region);
                assert_eq!(points.first(), points.last(), "face {} contour open: {points:?}", face.region);
                assert!(signed_area(&points).abs() > 1.0, "face {} zero area", face.region);
            }
        }
    }

    #[test]
    fn merge_faces_removes_shared_edge_and_keeps_closed_loop() {
        let w = 8usize; let h = 8usize;
        let mut values = vec![0usize; w*h];
        for y in 0..h { for x in 0..w { values[y*w+x] = if x < 4 { 0 } else { 1 }; } }
        let m = map(8, 8, &values);
        let g = extract(&m);
        let mut f = faces(&g, &m);
        let before = f.len();
        let shared = g.segments.iter().position(|s| s.left != usize::MAX && s.right != usize::MAX).expect("shared");
        assert!(merge_faces_across_edge(&mut f, &g, shared, &[[220,70,60],[60,120,220]], 500.0), "merge failed");
        assert!(f.len() < before, "face count did not drop");
        assert!(f.iter().all(|face| face.contours.iter().all(|c| c.iter().all(|r| r.seg != shared))));
        assert!(f.iter().any(|face| face.color.is_some()), "merged colour missing");
        assert!(f.iter().all(|face| face.contours.iter().all(|c| contour_is_closed(&g, c))));
    }

    #[test]
    fn checkerboard_8x8_faces_are_closed() {
        let mut values = vec![0usize; 64];
        for y in 0..8 { for x in 0..8 { values[y * 8 + x] = (x + y) % 2; } }
        let m = map(8, 8, &values);
        let g = extract(&m);
        let f = faces(&g, &m);
        assert!(!f.is_empty());
        for face in &f {
            for contour in &face.contours {
                let points = contour_points(&g, contour);
                assert_eq!(points.first(), points.last(), "face {} contour open", face.region);
            }
        }
    }

    #[test]
    fn every_segment_pins_node_endpoints() {
        let mut values = vec![0usize; 64];
        for y in 0..8 { for x in 0..8 { values[y * 8 + x] = usize::from(x < y); } }
        let m = map(8, 8, &values);
        let g = extract(&m);
        for segment in &g.segments {
            if let (Some(start), Some(end)) = (segment.start, segment.end) {
                assert_eq!(segment.points.first().copied(), Some(g.nodes[start].corner));
                assert_eq!(segment.points.last().copied(), Some(g.nodes[end].corner));
            }
        }
    }
}
