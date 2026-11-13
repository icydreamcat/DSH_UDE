//! Shared-edge chains: one cubic per maximal A/B boundary chain.

use std::collections::HashMap;
use ude_matte::curve::{CubicBezier, JoinKind, PathFunction};
use ude_matte::pen::fit_pen;

fn rdp(points: &[[f32;2]], eps: f32) -> Vec<[f32;2]> {
    if points.len()<=2 { return points.to_vec(); }
    let mut keep=vec![false;points.len()]; keep[0]=true; keep[points.len()-1]=true;
    let mut stack=vec![(0usize,points.len()-1)];
    while let Some((a,b))=stack.pop() {
        if b<=a+1 { continue; }
        let p=points[a]; let q=points[b];
        let dx=q[0]-p[0]; let dy=q[1]-p[1]; let den=(dx*dx+dy*dy).sqrt().max(1e-6);
        let mut best=0.0; let mut idx=a;
        for i in a+1..b {
            let d=((dy*points[i][0]-dx*points[i][1]+q[0]*p[1]-q[1]*p[0])/den).abs();
            if d>best { best=d; idx=i; }
        }
        if best>eps { keep[idx]=true; stack.push((a,idx)); stack.push((idx,b)); }
    }
    points.iter().enumerate().filter_map(|(i,p)| keep[i].then_some(*p)).collect()
}

fn catmull(points: &[[f32;2]]) -> Vec<[[f32;2];4]> {
    let n=points.len();
    if n<2 { return Vec::new(); }
    (0..n-1).map(|i| {
        let p0=points[i]; let p3=points[i+1];
        let prev=if i==0 {p0} else {points[i-1]};
        let next=if i+2<n {points[i+2]} else {p3};
        [p0,[p0[0]+(p3[0]-prev[0])/6.0,p0[1]+(p3[1]-prev[1])/6.0],
          [p3[0]-(next[0]-p0[0])/6.0,p3[1]-(next[1]-p0[1])/6.0],p3]
    }).collect()
}

fn main() {
    let args: Vec<String>=std::env::args().collect();
    if args.len()<3 { eprintln!("usage: shared_edge_chains <image> <out.svg> [tol]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let tol:f32=args.get(3).and_then(|s|s.parse().ok()).unwrap_or(20.0);
    let (w,h)=image.dimensions();
    let rgba=image.clone();
    let (wu,hu)=(w as usize,h as usize);
    let mut labels=vec![usize::MAX;wu*hu];
    let mut colors=Vec::new();
    for idx in 0..wu*hu {
        if labels[idx]!=usize::MAX { continue; }
        let wand=ude_matte::magic_wand::magic_wand(&rgba,((idx%wu) as u32,(idx/wu) as u32),tol);
        let mut members=Vec::new();
        for (i,a) in wand.alpha.iter().enumerate() { if *a>0.5 && labels[i]==usize::MAX { members.push(i); } }
        if members.is_empty() { continue; }
        let id=colors.len();
        let mut rs=Vec::new();
        for &i in &members { labels[i]=id; rs.push(image.get_pixel((i%wu) as u32,(i/wu) as u32)[0]); }
        rs.sort_unstable(); colors.push(rs[rs.len()/2]);
    }
    // boundary edges between pixel centers
    let mut edges: Vec<([f32;2],[f32;2],usize,usize,u32)> = Vec::new();
    for y in 0..hu { for x in 0..wu {
        let l=labels[y*wu+x];
        if x+1<wu && labels[y*wu+x+1]!=l {
            edges.push(([x as f32+0.5,y as f32+0.5],[x as f32+1.5,y as f32+0.5],l,labels[y*wu+x+1],0));
        }
        if y+1<hu && labels[(y+1)*wu+x]!=l {
            edges.push(([x as f32+0.5,y as f32+0.5],[x as f32+0.5,y as f32+1.5],l,labels[(y+1)*wu+x],1));
        }
    }}
    let key=|p:[f32;2]| ((p[0]*2.0) as i64, (p[1]*2.0) as i64);
    let mut at: HashMap<(i64,i64),Vec<usize>>=HashMap::new();
    for (i,e) in edges.iter().enumerate() { at.entry(key(e.0)).or_default().push(i); at.entry(key(e.1)).or_default().push(i); }
    let mut used=vec![false;edges.len()];
    let mut chains: Vec<(f64,Vec<[f32;2]>)>=Vec::new();
    for start in 0..edges.len() {
        if used[start] { continue; }
        used[start]=true;
        let mut pts=vec![edges[start].0,edges[start].1];
        let mut end=edges[start].1;
        loop {
            let cand: Vec<usize> = at.get(&key(end)).cloned().unwrap_or_default();
            if cand.len()!=2 { break; }
            let mut next=None;
            for &e in &cand { if !used[e] { next=Some(e); } }
            let Some(e)=next else { break; };
            used[e]=true;
            let (a,b)= (edges[e].0,edges[e].1);
            let p=if key(a)==key(end) { b } else { a };
            pts.push(p); end=p;
        }
        if pts.len()>=4 { chains.push((pts.len() as f64,pts)); }
    }
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    let mut cubics=0usize;
    for (_,pts) in &chains {
        let simple=rdp(pts,0.8);
        if simple.len()<2 { continue; }
        for q in catmull(&simple) {
            cubics+=1;
            svg.push_str(&format!("<path d=\"M{:.2},{:.2} C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" fill=\"none\" stroke=\"lime\" stroke-width=\"0.7\"/>",q[0][0],q[0][1],q[1][0],q[1][1],q[2][0],q[2][1],q[3][0],q[3][1]));
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2],svg).unwrap();
    println!("labels={} edges={} chains={} cubics={}",colors.len(),edges.len(),chains.len(),cubics);
}
