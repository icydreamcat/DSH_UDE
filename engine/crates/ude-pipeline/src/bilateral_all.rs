//! Global shared-edge stage.  Each edge gets exactly one cubic function;
//! faces only reference edges.  No point fitting.

use ude_matte::curve::{CubicBezier, JoinKind, PathFunction};
use ude_matte::region_graph::{extract, faces, Face, Graph, LabelMap};

pub struct Output {
    pub graph: Graph,
    pub faces: Vec<Face>,
}

impl Output {
    pub fn graph_width(&self) -> u32 { self.graph.segments.iter().flat_map(|s| s.points.iter()).map(|p| p.0).max().unwrap_or(0) as u32 + 2 }
    pub fn graph_height(&self) -> u32 { self.graph.segments.iter().flat_map(|s| s.points.iter()).map(|p| p.1).max().unwrap_or(0) as u32 + 2 }
}

fn catmull_edge(points: &[(i32,i32)]) -> PathFunction {
    let n=points.len();
    let p0=[points[0].0 as f32, points[0].1 as f32];
    let p3=[points[n-1].0 as f32, points[n-1].1 as f32];
    let a=[points[(n/3).max(1).min(n-1)].0 as f32, points[(n/3).max(1).min(n-1)].1 as f32];
    let b=[points[(2*n/3).max(1).min(n-1)].0 as f32, points[(2*n/3).max(1).min(n-1)].1 as f32];
    let p1=[p0[0]+(a[0]-p0[0])*0.66, p0[1]+(a[1]-p0[1])*0.66];
    let p2=[p3[0]+(b[0]-p3[0])*0.66, p3[1]+(b[1]-p3[1])*0.66];
    PathFunction { segments: vec![CubicBezier{p0,p1,p2,p3}], joins: vec![JoinKind::Corner], closed: false }
}

pub fn fit(map: &LabelMap) -> Output {
    let mut graph=extract(map);
    for s in &mut graph.segments {
        if s.points.len()>=2 { s.function=Some(catmull_edge(&s.points)); }
    }
    let face_list=faces(&graph,map);
    Output { graph, faces: face_list }
}
