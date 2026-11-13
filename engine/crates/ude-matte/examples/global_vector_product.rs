//! Full vector product from one global continuous boundary field.

use std::collections::HashMap;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::curve::PathFunction;
use ude_matte::pen::fit_pen;
use ude_matte::AlphaPlane;

fn blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r=(sigma*3.0).ceil() as i32;
    let mut k=Vec::new(); let mut s=0.0;
    for i in -r..=r { let v=(-(i*i) as f32/(2.0*sigma*sigma)).exp(); k.push(v); s+=v; }
    for v in &mut k { *v/=s; }
    let mut t=vec![0.0;w*h];
    for y in 0..h { for x in 0..w {
        let mut a=0.0;
        for (i,v) in k.iter().enumerate() { let xx=(x as i32+i as i32-r).clamp(0,w as i32-1) as usize; a+=src[y*w+xx]*v; }
        t[y*w+x]=a;
    }}
    let mut o=vec![0.0;w*h];
    for y in 0..h { for x in 0..w {
        let mut a=0.0;
        for (i,v) in k.iter().enumerate() { let yy=(y as i32+i as i32-r).clamp(0,h as i32-1) as usize; a+=t[yy*w+x]*v; }
        o[y*w+x]=a;
    }}
    o
}

fn area_centroid(p: &[[f32;2]]) -> (f32,[f32;2]) {
    let n=p.len(); let mut a=0.0; let mut cx=0.0; let mut cy=0.0;
    for i in 0..n {
        let q=p[i]; let r=p[(i+1)%n];
        let cr=q[0]*r[1]-r[0]*q[1];
        a+=cr; cx+=(q[0]+r[0])*cr; cy+=(q[1]+r[1])*cr;
    }
    a*=0.5;
    if a.abs()<1e-6 { return (0.0,p[0]); }
    (a,[cx/(6.0*a),cy/(6.0*a)])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len()<3 { eprintln!("usage: global_vector_product <clean.png> <out.svg> [sigma]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let sigma:f32=args.get(3).and_then(|s|s.parse().ok()).unwrap_or(1.6);
    let (w,h)=image.dimensions(); let (wu,hu)=(w as usize,h as usize);
    let mut palette=Vec::new(); let mut index:HashMap<[u8;3],usize>=HashMap::new();
    let mut labels=vec![0usize;wu*hu];
    for (i,p) in image.pixels().enumerate() {
        let c=[p[0],p[1],p[2]];
        let id=*index.entry(c).or_insert_with(||{palette.push(c);palette.len()-1});
        labels[i]=id;
    }
    let mut boundary=vec![0.0f32;wu*hu];
    for y in 0..hu { for x in 0..wu {
        let l=labels[y*wu+x]; let mut e=false;
        if x>0 && labels[y*wu+x-1]!=l {e=true;}
        if x+1<wu && labels[y*wu+x+1]!=l {e=true;}
        if y>0 && labels[(y-1)*wu+x]!=l {e=true;}
        if y+1<hu && labels[(y+1)*wu+x]!=l {e=true;}
        if e { boundary[y*wu+x]=1.0; }
    }}
    let field=blur(&boundary,wu,hu,sigma);
    let plane=AlphaPlane{width:w,height:h,alpha:field,confidence:vec![1.0;wu*hu]};
    let loops=chain_segments(&iso_segments(&plane,0.5));
    let mut items: Vec<(f32, PathFunction, [u8;3])> = Vec::new();
    let mut segs=0usize;
    for pts in &loops {
        if pts.len()<4 { continue; }
        let (a,c)=area_centroid(pts);
        if a.abs()<4.0 { continue; }
        let gx=c[0].clamp(0.0,w as f32-1.0) as usize;
        let gy=c[1].clamp(0.0,h as f32-1.0) as usize;
        let color=palette.get(labels[gy*wu+gx]).copied().unwrap_or([0,0,0]);
        let pen=fit_pen(pts,0.45);
        if pen.nodes.len()<2 { continue; }
        let path=PathFunction::from_pen(&pen).merge_adjacent(0.35);
        if path.segments.is_empty() { continue; }
        segs+=path.segments.len();
        items.push((a.abs(),path,color));
    }
    items.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    for (_,path,c) in &items {
        svg.push_str(&format!("<path d=\"M{:.2},{:.2} ",path.segments[0].p0[0],path.segments[0].p0[1]));
        for s in &path.segments {
            svg.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",s.p1[0],s.p1[1],s.p2[0],s.p2[1],s.p3[0],s.p3[1]));
        }
        svg.push_str(&format!("Z\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>",c[0],c[1],c[2]));
    }
    svg.push_str("</svg>");
    std::fs::write(&args[2],svg).unwrap();
    println!("loops={} segments={} colors={}",items.len(),segs,palette.len());
}
