//! Thin-line barrier: high local gradient pixels are excluded from region
//! growth, so thin edges keep their own labels.

use crate::sample::SampledImage;

pub fn thin_lines(image: &SampledImage) -> Vec<bool> {
    let w=image.width as usize; let h=image.height as usize;
    let lum: Vec<f32> = image.rgb.iter().map(|c| 0.299*c[0] as f32 + 0.587*c[1] as f32 + 0.114*c[2] as f32).collect();
    let mut grad=vec![0.0f32;w*h];
    for y in 1..h-1 { for x in 1..w-1 {
        let i=y*w+x;
        let gx = -lum[i-w-1] - 2.0*lum[i-1] - lum[i+w-1] + lum[i-w+1] + 2.0*lum[i+1] + lum[i+w+1];
        let gy = -lum[i-w-1] - 2.0*lum[i-w] - lum[i-w+1] + lum[i+w-1] + 2.0*lum[i+w] + lum[i+w+1];
        grad[i]=(gx*gx+gy*gy).sqrt();
    }}
    let n=(w*h) as f32;
    let mean=grad.iter().sum::<f32>()/n;
    let var=grad.iter().map(|g|(g-mean).powi(2)).sum::<f32>()/n;
    let threshold=mean+1.2*var.sqrt();
    grad.iter().map(|g|*g>threshold).collect()
}
