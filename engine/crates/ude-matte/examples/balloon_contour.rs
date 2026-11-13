//! Balloon-style global contour evolution.
//!
//! One closed curve; every point moves at once under
//!   data force (d_A - d_B) + curvature + pressure.
//! No per-point rejection, no per-edge fit.

use std::collections::VecDeque;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::AlphaPlane;

fn distance(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d = vec![f32::MAX; w*h];
    let mut q = VecDeque::new();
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

fn sample(f: &[f32], w: usize, h: usize, p: [f32;2]) -> f32 {
    let x=p[0].floor() as i32; let y=p[1].floor() as i32;
    if x<0||y<0||x>=w as i32-1||y>=h as i32-1 { return 0.0; }
    let fx=p[0]-x as f32; let fy=p[1]-y as f32;
    let i=y as usize*w+x as usize;
    f[i]*(1.0-fx)*(1.0-fy) + f[i+1]*fx*(1.0-fy) + f[i+w]*(1.0-fx)*fy + f[i+w+1]*fx*fy
}

fn resample(points: &[[f32;2]], n: usize) -> Vec<[f32;2]> {
    let mut cum=vec![0.0f32];
    for i in 1..points.len() {
        cum.push(cum[i-1] + ((points[i][0]-points[i-1][0]).powi(2)+(points[i][1]-points[i-1][1]).powi(2)).sqrt());
    }
    let total=*cum.last().unwrap_or(&1.0);
    (0..n).map(|i| {
        let target=total*i as f32/n as f32;
        let mut k=1; while k<cum.len() && cum[k]<target {k+=1;}
        let a=points[(k-1).min(points.len()-1)]; let b=points[k.min(points.len()-1)];
        let seg=(cum[k.min(cum.len()-1)]-cum[k-1]).max(1e-6);
        let t=((target-cum[k-1])/seg).clamp(0.0,1.0);
        [a[0]+(b[0]-a[0])*t, a[1]+(b[1]-a[1])*t]
    }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: balloon_contour <image> <out.svg> [tol] [iters]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let tol: f32=args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let iters: usize=args.get(4).and_then(|s| s.parse().ok()).unwrap_or(120);
    let (w,h)=image.dimensions(); let (wu,hu)=(w as usize,h as usize);
    let wand=ude_matte::magic_wand::magic_wand(&image,(0,0),tol);
    let a:Vec<bool>=wand.alpha.iter().map(|v| *v>0.5).collect();
    let b:Vec<bool>=a.iter().map(|v| !*v).collect();
    let da=distance(&a,wu,hu); let db=distance(&b,wu,hu);
    let f:Vec<f32>=(0..wu*hu).map(|i| da[i]-db[i]).collect();
    let plane=AlphaPlane{width:w,height:h,alpha:wand.alpha.clone(),confidence:vec![1.0;wu*hu]};
    let raw=chain_segments(&iso_segments(&plane,0.5)).into_iter().max_by_key(|p| p.len()).unwrap_or_default();
    if raw.len()<16 { eprintln!("no contour"); std::process::exit(1); }
    let mut pts=resample(&raw,512);
    let n=pts.len();
    let before: f32 = pts.iter().map(|p| sample(&f,wu,hu,*p).abs()).sum::<f32>()/n as f32;
    let pressure=0.04f32; let data=0.55f32; let smooth=0.22f32;
    for _ in 0..iters {
        let old=pts.clone();
        for i in 0..n {
            let prev=old[(i+n-1)%n]; let next=old[(i+1)%n]; let p=old[i];
            let tx=next[0]-prev[0]; let ty=next[1]-prev[1];
            let tl=(tx*tx+ty*ty).sqrt().max(1e-6);
            let nx=-ty/tl; let ny=tx/tl;
            let fv=sample(&f,wu,hu,p);
            let lap=[(prev[0]+next[0])*0.5-p[0], (prev[1]+next[1])*0.5-p[1]];
            let vdata=fv*data;
            let vp=pressure;
            pts[i]=[p[0]+(vdata+vp)*nx+smooth*lap[0], p[1]+(vdata+vp)*ny+smooth*lap[1]];
        }
        if pts.iter().any(|p| p[0]<2.0||p[1]<2.0||p[0]>w as f32-2.0||p[1]>h as f32-2.0) { break; }
        if (iters % 20)==0 { pts=resample(&pts,n); }
    }
    let after: f32 = pts.iter().map(|p| sample(&f,wu,hu,*p).abs()).sum::<f32>()/n as f32;
    let mut svg=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image href="{}" width="{w}" height="{h}"/>"##,
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy());
    svg.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"red\" stroke-width=\"1\" opacity=\"0.6\"/>",
        raw.iter().map(|p| format!("{:.2},{:.2}",p[0],p[1])).collect::<Vec<_>>().join(" ")));
    svg.push_str(&format!("<polygon points=\"{}\" fill=\"none\" stroke=\"lime\" stroke-width=\"1.4\"/>",
        pts.iter().map(|p| format!("{:.2},{:.2}",p[0],p[1])).collect::<Vec<_>>().join(" ")));
    svg.push_str("</svg>");
    std::fs::write(&args[2],svg).unwrap();
    println!("mean|f| {before:.3} -> {after:.3} points={n}");
}
