//! Inverse edge test: region seeds claim cores; the complement is edge pixels.

use std::collections::HashMap;
use image::Rgba;

fn main() {
    let args: Vec<String>=std::env::args().collect();
    if args.len()<3 { eprintln!("usage: inverse_edges <image> <out.png> [tol]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let tol:f32=args.get(3).and_then(|s|s.parse().ok()).unwrap_or(6.0);
    let (w,h)=image.dimensions(); let (wu,hu)=(w as usize,h as usize);
    let mut counts:HashMap<[u8;3],usize>=HashMap::new();
    for p in image.pixels(){*counts.entry([p[0],p[1],p[2]]).or_default()+=1;}
    let mut palette:Vec<[u8;3]>=counts.keys().copied().collect();
    palette.sort_by_key(|c|std::cmp::Reverse(counts[c])); palette.truncate(256);
    let mut claimed=vec![false;wu*hu];
    for color in &palette {
        let seed=image.pixels().position(|p|p[0]==color[0]&&p[1]==color[1]&&p[2]==color[2]);
        let Some(seed)=seed else {continue;};
        let wand=ude_matte::magic_wand::magic_wand(&image,((seed%wu) as u32,(seed/wu) as u32),tol);
        for (i,a) in wand.alpha.iter().enumerate(){if *a>0.5{claimed[i]=true;}}
    }
    let mut out=image.clone();
    let mut edge=0usize;
    for (i,p) in out.pixels_mut().enumerate(){
        if !claimed[i] { edge+=1; *p=Rgba([255,40,40,255]); }
        else { *p=Rgba([(p[0] as f32*0.45) as u8,(p[1] as f32*0.45) as u8,(p[2] as f32*0.45) as u8,255]); }
    }
    out.save(&args[2]).unwrap();
    println!("palette={} tol={tol} claimed={} edge={} ({:.2}%)",palette.len(),wu*hu-edge,edge,edge as f32/(wu*hu) as f32*100.0);
}
