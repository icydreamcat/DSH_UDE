//! Closed bilateral boundaries per label: d_in - d_out = 0.

use std::collections::{HashMap, VecDeque};
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::AlphaPlane;

fn distance(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d=vec![f32::MAX;w*h]; let mut q=VecDeque::new();
    for i in 0..w*h { if mask[i] { d[i]=0.0; q.push_back(i); } }
    while let Some(i)=q.pop_front() {
        let x=i%w; let y=i/w;
        for (dx,dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
            let nx=x as i32+dx; let ny=y as i32+dy;
            if nx<0||ny<0||nx>=w as i32||ny>=h as i32 {continue;}
            let ni=ny as usize*w+nx as usize;
            if d[ni]>d[i]+1.0 { d[ni]=d[i]+1.0; q.push_back(ni); }
        }
    }
    d
}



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

fn simplify_closed(points: &[[f32;2]], eps: f32) -> Vec<[f32;2]> {
    if points.len()<8 { return points.to_vec(); }
    let n=points.len();
    let a=rdp(&points[..n/2+1],eps);
    let b=rdp(&points[n/2..],eps);
    let mut out=a; out.extend_from_slice(&b[1..]);
    out
}

fn catmull_closed(points: &[[f32;2]]) -> Vec<[[f32;2];4]> {
    let n=points.len();
    let mut out=Vec::with_capacity(n);
    for i in 0..n {
        let p0=points[i]; let p3=points[(i+1)%n];
        let prev=points[(i+n-1)%n]; let next=points[(i+2)%n];
        out.push([
            p0,
            [p0[0]+(p3[0]-prev[0])/6.0, p0[1]+(p3[1]-prev[1])/6.0],
            [p3[0]-(next[0]-p0[0])/6.0, p3[1]-(next[1]-p0[1])/6.0],
            p3,
        ]);
    }
    out
}

fn main() {
    let args: Vec<String>=std::env::args().collect();
    if args.len()<3 { eprintln!("usage: closed_bilateral <image> <out.svg> [tol]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let tol:f32=args.get(3).and_then(|s|s.parse().ok()).unwrap_or(20.0);
    let (w,h)=image.dimensions(); let (wu,hu)=(w as usize,h as usize);
    let rgba=image.clone();
    let mut labels=vec![usize::MAX;wu*hu]; let mut colors=Vec::new();
    for idx in 0..wu*hu {
        if labels[idx]!=usize::MAX { continue; }
        let wand=ude_matte::magic_wand::magic_wand(&rgba,((idx%wu) as u32,(idx/wu) as u32),tol);
        let mut members=Vec::new();
        for (i,a) in wand.alpha.iter().enumerate() { if *a>0.5 && labels[i]==usize::MAX { members.push(i); } }
        if members.is_empty() { labels[idx]=usize::MAX; continue; }
        let id=colors.len();
        let mut rs=Vec::new(); let mut gs=Vec::new(); let mut bs=Vec::new();
        for &i in &members { labels[i]=id; let p=image.get_pixel((i%wu) as u32,(i/wu) as u32); rs.push(p[0]);gs.push(p[1]);bs.push(p[2]); }
        rs.sort_unstable();gs.sort_unstable();bs.sort_unstable();
        colors.push([rs[rs.len()/2],gs[gs.len()/2],bs[bs.len()/2]]);
    }
    let mut faces: Vec<(f32,Vec<[f32;2]>,[u8;3])>=Vec::new();
    for id in 0..colors.len() {
        let mut x0=w; let mut y0=h; let mut x1=0; let mut y1=0;
        for y in 0..hu { for x in 0..wu { if labels[y*wu+x]==id { x0=x0.min(x as u32);y0=y0.min(y as u32);x1=x1.max(x as u32);y1=y1.max(y as u32); } } }
        if x1<=x0||y1<=y0 { continue; }
        let m=4u32; x0=x0.saturating_sub(m);y0=y0.saturating_sub(m);x1=(x1+m).min(w-1);y1=(y1+m).min(h-1);
        let lw=(x1-x0+1) as usize; let lh=(y1-y0+1) as usize;
        let mut inside=vec![false;lw*lh];
        for yy in 0..lh { for xx in 0..lw { inside[yy*lw+xx]=labels[(y0 as usize+yy)*wu+x0 as usize+xx]==id; } }
        let din=distance(&inside,lw,lh);
        let outside:Vec<bool>=inside.iter().map(|v|!*v).collect();
        let dout=distance(&outside,lw,lh);
        let f:Vec<f32>=(0..lw*lh).map(|i| din[i]-dout[i]).collect();
        let plane=AlphaPlane{width:x1-x0+1,height:y1-y0+1,alpha:f,confidence:vec![1.0;lw*lh]};
        for pts in chain_segments(&iso_segments(&plane,0.0)) {
            if pts.len()<4 { continue; }
            let global:Vec<[f32;2]>=pts.iter().map(|p|[p[0]+x0 as f32,p[1]+y0 as f32]).collect();
            let mut a=0.0; for i in 0..global.len(){ let q=global[i];let r=global[(i+1)%global.len()];a+=q[0]*r[1]-r[0]*q[1]; }
            faces.push((a.abs()*0.5,global,colors[id]));
        }
    }
    faces.sort_by(|a,b|b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="black"/>"##);
    let mut total_segs=0usize;
    for (_,pts,c) in &faces {
        let simplified=simplify_closed(pts,0.75);
        if simplified.len()<4 { continue; }
        let curves=catmull_closed(&simplified);
        if curves.is_empty() { continue; }
        total_segs+=curves.len();
        let mut d=String::new();
        d.push_str(&format!("M{:.2},{:.2} ",curves[0][0][0],curves[0][0][1]));
        for q in &curves {
            d.push_str(&format!("C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} ",q[1][0],q[1][1],q[2][0],q[2][1],q[3][0],q[3][1]));
        }
        d.push('Z');
        svg.push_str(&format!("<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"/>",c[0],c[1],c[2]));
    }
    eprintln!("cubic_segments={total_segs}");
    svg.push_str("</svg>");
    std::fs::write(&args[2],svg).unwrap();
    println!("labels={} faces={}",colors.len(),faces.len());
}
