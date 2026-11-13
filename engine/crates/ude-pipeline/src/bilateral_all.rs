//! Closed bilateral stage: every region boundary is the zero level set of
//! d_in - d_out, so faces close naturally.  No per-edge fitting.

use std::collections::VecDeque;
use ude_matte::contour::{chain_segments, iso_segments};
use ude_matte::region_graph::LabelMap;
use ude_matte::AlphaPlane;

#[derive(Debug, Clone)]
pub struct Face {
    pub region: usize,
    pub loops: Vec<Vec<[f32; 2]>>,
}

pub struct Output {
    pub width: u32,
    pub height: u32,
    pub faces: Vec<Face>,
}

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

pub fn fit(map: &LabelMap) -> Output {
    let w=map.width as usize; let h=map.height as usize;
    let mut faces=Vec::new();
    let mut min_label=usize::MAX; let mut max_label=0usize;
    for l in &map.labels { if *l!=usize::MAX { min_label=min_label.min(*l); max_label=max_label.max(*l); } }
    if min_label==usize::MAX { return Output{width:map.width,height:map.height,faces}; }
    for id in min_label..=max_label {
        let (mut x0,mut y0,mut x1,mut y1)=(w,h,0usize,0usize);
        let mut any=false;
        for y in 0..h { for x in 0..w { if map.labels[y*w+x]==id { any=true; x0=x0.min(x);y0=y0.min(y);x1=x1.max(x);y1=y1.max(y); } } }
        if !any { continue; }
        let m=4usize;
        x0=x0.saturating_sub(m); y0=y0.saturating_sub(m); x1=(x1+m).min(w-1); y1=(y1+m).min(h-1);
        let lw=x1-x0+1; let lh=y1-y0+1;
        let mut inside=vec![false;lw*lh];
        for yy in 0..lh { for xx in 0..lw { inside[yy*lw+xx]=map.labels[(y0+yy)*w+x0+xx]==id; } }
        let din=distance(&inside,lw,lh);
        let outside:Vec<bool>=inside.iter().map(|v|!*v).collect();
        let dout=distance(&outside,lw,lh);
        let f:Vec<f32>=(0..lw*lh).map(|i| din[i]-dout[i]).collect();
        let plane=AlphaPlane{width:lw as u32,height:lh as u32,alpha:f,confidence:vec![1.0;lw*lh]};
        let mut loops=Vec::new();
        for pts in chain_segments(&iso_segments(&plane,0.0)) {
            if pts.len()<4 { continue; }
            loops.push(pts.iter().map(|p| [p[0]+x0 as f32,p[1]+y0 as f32]).collect());
        }
        if !loops.is_empty() { faces.push(Face{region:id,loops}); }
    }
    Output{width:map.width,height:map.height,faces}
}
