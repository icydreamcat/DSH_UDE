//! Bilateral interface stage: two colour domains, one global curve.
//!
//! Initial curve comes from the label boundary (wand output).  The final curve
//! is obtained by global displacement under d_A - d_B, curvature and pressure.
//! No point fitting is performed here.

use std::collections::VecDeque;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::region_graph::LabelMap;
use ude_matte::AlphaPlane;
use crate::sample::SampledImage;

#[derive(Debug)]
pub enum Error { Unavailable }

#[derive(Debug, Clone)]
pub struct Face {
    pub region: usize,
    pub points: Vec<[f32; 2]>,
    pub color: [u8; 3],
}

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
    f[i]*(1.0-fx)*(1.0-fy)+f[i+1]*fx*(1.0-fy)+f[i+w]*(1.0-fx)*fy+f[i+w+1]*fx*fy
}

fn resample(points: &[[f32;2]], n: usize) -> Vec<[f32;2]> {
    let mut cum=vec![0.0f32];
    for i in 1..points.len() {
        cum.push(cum[i-1]+((points[i][0]-points[i-1][0]).powi(2)+(points[i][1]-points[i-1][1]).powi(2)).sqrt());
    }
    let total=*cum.last().unwrap_or(&1.0);
    (0..n).map(|i| {
        let target=total*i as f32/n as f32;
        let mut k=1; while k<cum.len()&&cum[k]<target {k+=1;}
        let a=points[(k-1).min(points.len()-1)]; let b=points[k.min(points.len()-1)];
        let seg=(cum[k.min(cum.len()-1)]-cum[k-1]).max(1e-6);
        let t=((target-cum[k-1])/seg).clamp(0.0,1.0);
        [a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t]
    }).collect()
}

pub fn fit(map: &LabelMap, image: &SampledImage) -> Result<Vec<Face>, Error> {
    let w=map.width as usize; let h=map.height as usize;
    let a: Vec<bool> = map.labels.iter().map(|l| *l==0).collect();
    let b: Vec<bool> = map.labels.iter().map(|l| *l==1).collect();
    let da=distance(&a,w,h); let db=distance(&b,w,h);
    let f: Vec<f32> = (0..w*h).map(|i| da[i]-db[i]).collect();
    let plane=AlphaPlane{width:map.width,height:map.height,alpha:a.iter().map(|v| if *v {1.0} else {0.0}).collect(),confidence:vec![1.0;w*h]};
    let raw=chain_segments(&iso_segments(&plane,0.5)).into_iter().max_by_key(|p| p.len()).unwrap_or_default();
    if raw.len()<16 { return Err(Error::Unavailable); }
    let mut pts=resample(&raw,512);
    let n=pts.len();
    let (pressure,data,smooth)=(0.04f32,0.55f32,0.22f32);
    for _ in 0..80 {
        let old=pts.clone();
        for i in 0..n {
            let prev=old[(i+n-1)%n]; let next=old[(i+1)%n]; let p=old[i];
            let tx=next[0]-prev[0]; let ty=next[1]-prev[1];
            let tl=(tx*tx+ty*ty).sqrt().max(1e-6);
            let nx=-ty/tl; let ny=tx/tl;
            let fv=sample(&f,w,h,p);
            let lap=[(prev[0]+next[0])*0.5-p[0],(prev[1]+next[1])*0.5-p[1]];
            let v=fv*data+pressure;
            pts[i]=[p[0]+v*nx+smooth*lap[0],p[1]+v*ny+smooth*lap[1]];
        }
        if pts.iter().any(|p| p[0]<2.0||p[1]<2.0||p[0]>map.width as f32-2.0||p[1]>map.height as f32-2.0) { break; }
    }
    let mut rs=Vec::new(); let mut gs=Vec::new(); let mut bs=Vec::new();
    for y in 0..image.height { for x in 0..image.width {
        let l=map.labels[((y+1)*map.width + x+1) as usize];
        if l==1 { let c=image.rgb[(y*image.width+x) as usize]; rs.push(c[0]); gs.push(c[1]); bs.push(c[2]); }
    }}
    let color = if rs.is_empty() { [200,120,40] } else {
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        [rs[rs.len()/2],gs[gs.len()/2],bs[bs.len()/2]]
    };
    Ok(vec![Face{region:1,points:pts,color}])
}
