//! Diagnostic: two fronts before collision.

use std::collections::VecDeque;
use image::Rgba;

fn distance(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d=vec![f32::MAX;w*h];
    let mut q=VecDeque::new();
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

fn main() {
    let args: Vec<String>=std::env::args().collect();
    if args.len()<3 { eprintln!("usage: two_front_before <image> <out.png> [t]"); std::process::exit(2); }
    let image=image::open(&args[1]).expect("image").to_rgba8();
    let t:f32=args.get(3).and_then(|s|s.parse().ok()).unwrap_or(8.0);
    let (w,h)=image.dimensions(); let (wu,hu)=(w as usize,h as usize);
    let wand=ude_matte::magic_wand::magic_wand(&image,(0,0),20.0);
    let a:Vec<bool>=wand.alpha.iter().map(|v|*v>0.5).collect();
    let b:Vec<bool>=a.iter().map(|v|!*v).collect();
    let da=distance(&a,wu,hu); let db=distance(&b,wu,hu);
    let mut out=image.clone();
    for y in 0..hu { for x in 0..wu {
        let i=y*wu+x;
        let p=out.get_pixel_mut(x as u32,y as u32);
        let src=p[0] as f32;
        let sg=p[1] as f32;
        let sb=p[2] as f32;
        let mut c=[(src*0.55) as u8,(sg*0.55) as u8,(sb*0.55) as u8];
        if b[i] && da[i]<=t { c=[220,45,45]; }   // A front invading B
        if a[i] && db[i]<=t { c=[50,110,230]; }  // B front invading A
        // shared anchor / initial wand edge
        let edge = (a[i] && ((x>0&&!a[i-1])||(x+1<wu&&!a[i+1])||(y>0&&!a[i-wu])||(y+1<hu&&!a[i+wu])));
        if edge { c=[40,220,90]; }
        *p=Rgba([c[0],c[1],c[2],255]);
    }}
    out.save(&args[2]).unwrap();
    println!("t={t} front_pixels_a={} front_pixels_b={}",da.iter().filter(|v|**v<=t).count(),db.iter().filter(|v|**v<=t).count());
}
