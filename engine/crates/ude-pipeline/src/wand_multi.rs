//! Multi-label magic-wand stage.

use crate::sample::SampledImage;

pub struct WandLabels {
    pub labels: Vec<usize>,
    pub colors: Vec<[u8; 3]>,
}

pub fn labels(image: &SampledImage, tolerance: f32, barrier: &[bool]) -> WandLabels {
    let rgba = image::RgbaImage::from_raw(
        image.width, image.height,
        image.rgb.iter().flat_map(|c| [c[0],c[1],c[2],255]).collect(),
    ).expect("same dims");
    let (w,h)=(image.width as usize,image.height as usize);
    let mut assigned=vec![false;w*h];
    let mut labels=vec![0usize;w*h];
    let mut colors=Vec::new();
    for idx in 0..w*h {
        if assigned[idx] || barrier[idx] { continue; }
        let wand=ude_matte::magic_wand::magic_wand(&rgba,((idx%w) as u32,(idx/w) as u32),tolerance);
        let mut members=Vec::new();
        for (i,a) in wand.alpha.iter().enumerate() { if *a>0.5 && !assigned[i] && !barrier[i] { members.push(i); } }
        if members.is_empty() { assigned[idx]=true; continue; }
        let id=colors.len();
        let mut rs=Vec::new(); let mut gs=Vec::new(); let mut bs=Vec::new();
        for &i in &members {
            assigned[i]=true; labels[i]=id;
            let c=image.rgb[i]; rs.push(c[0]); gs.push(c[1]); bs.push(c[2]);
        }
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        colors.push([rs[rs.len()/2],gs[gs.len()/2],bs[bs.len()/2]]);
    }
    // Barrier pixels become their own connected components, so thin lines are
    // not absorbed by the region wand.
    let (w,h)=(image.width as usize,image.height as usize);
    let mut seen=vec![false;w*h];
    for start in 0..w*h {
        if !barrier[start] || seen[start] { continue; }
        let mut stack=vec![start]; seen[start]=true; let mut members=Vec::new();
        while let Some(i)=stack.pop() {
            members.push(i);
            let x=i%w; let y=i/w;
            for (dx,dy) in [(-1i32,0i32),(1,0),(0,-1),(0,1)] {
                let nx=x as i32+dx; let ny=y as i32+dy;
                if nx<0||ny<0||nx>=w as i32||ny>=h as i32 {continue;}
                let ni=ny as usize*w+nx as usize;
                if barrier[ni] && !seen[ni] { seen[ni]=true; stack.push(ni); }
            }
        }
        let id=colors.len();
        let mut rs=Vec::new(); let mut gs=Vec::new(); let mut bs=Vec::new();
        for &i in &members { labels[i]=id; let c=image.rgb[i]; rs.push(c[0]); gs.push(c[1]); bs.push(c[2]); }
        rs.sort_unstable(); gs.sort_unstable(); bs.sort_unstable();
        colors.push([rs[rs.len()/2],gs[gs.len()/2],bs[bs.len()/2]]);
    }
    WandLabels { labels, colors }
}
