//! Bakes the places a run goes through.
//!
//! Each place becomes four pictures the page puts back together: the stone and
//! haze, the lamps (one subroutine per colour channel), the doorway and sun
//! shafts, and depth. Kept apart, a subroutine's light can go out and take
//! its glow on the stone with it.
//!
//! Usage: `cargo run --release -p icebreach-scenes -- <folder> [width] [place...]`
//! With no places named, it bakes them all.

mod light;
mod place;
mod shape;

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, thread};

use glam::{Vec3, vec3};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};

use light::Light;
use place::{PLACES, Place};
use shape::random;

/// The camera. The page repeats these numbers to move it.
const EYE: Vec3 = vec3(0.0, 5.2, 0.0);
const PITCH: f32 = 0.225;
const FOCAL: f32 = 1.34;
/// Where the avenue's middle falls across the picture.
const CENTRE: f32 = 0.40;
const ASPECT: f32 = 1.6;

/// Brightest value kept in each picture.
const BASE_RANGE: f32 = 2.0;
/// Rays per pixel, along each side.
const SAMPLES: u32 = 2;

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let folder = arguments.next().ok_or("say which folder to write to")?;
    let width = arguments.next().map_or(Ok(1_600), |width| width.parse())?;
    let wanted: Vec<String> = arguments.collect();
    let named = |place: &&Place| wanted.is_empty() || wanted.iter().any(|n| n == place.name);
    for place in PLACES.iter().filter(named) {
        bake(place, Path::new(&folder), width)?;
        println!("{}", place.name);
    }
    Ok(())
}

#[allow(clippy::cast_precision_loss, reason = "pictures are small")]
fn bake(place: &Place, folder: &Path, width: u32) -> Result<(), Box<dyn Error>> {
    let height = width * 5 / 8;
    let next_row = AtomicU32::new(0);
    let render_rows = || {
        let mut rows = Vec::new();
        loop {
            let y = next_row.fetch_add(1, Ordering::Relaxed);
            if y >= height {
                return rows;
            }
            let pixel = |x| average(place, x as f32, y as f32, width as f32, height as f32);
            rows.push((y, (0..width).map(pixel).collect::<Vec<Light>>()));
        }
    };
    let workers = thread::available_parallelism()?.get();
    let rows: Vec<(u32, Vec<Light>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..workers).map(|_| scope.spawn(render_rows)).collect();
        let done = workers.into_iter().map(|worker| worker.join());
        done.flat_map(|rows| rows.expect("rendering does not panic"))
            .collect()
    });
    let mut distances = vec![0.0; (width * height) as usize];
    let mut pictures = [(); 3].map(|()| RgbImage::new(width, height));
    for (y, row) in rows {
        for (x, light) in (0..).zip(row) {
            distances[(y * width + x) as usize] = light.distance;
            let encoded = [
                light.base / BASE_RANGE,
                light.bars,
                vec3(light.door, light.shafts, 0.0),
            ];
            for (picture, value) in pictures.iter_mut().zip(encoded) {
                picture.put_pixel(x, y, encode(value));
            }
        }
    }
    for (picture, (layer, quality)) in
        pictures
            .iter()
            .zip([("base", 88), ("bars", 80), ("air", 90)])
    {
        let file = File::create(folder.join(format!("{}-{layer}.jpg", place.name)))?;
        JpegEncoder::new_with_quality(BufWriter::new(file), quality).encode_image(picture)?;
    }
    // Half the size is plenty for depth. Of each four pixels the nearest wins,
    // so near things keep whole edges.
    let depth = RgbImage::from_fn(width / 2, height / 2, |x, y| {
        let at = |dx, dy| distances[((y * 2 + dy) * width + x * 2 + dx) as usize];
        let nearest = at(0, 0).min(at(1, 0)).min(at(0, 1)).min(at(1, 1));
        encode_depth(nearest)
    });
    depth.save(folder.join(format!("{}-depth.png", place.name)))?;
    Ok(())
}

/// Distance on a log scale from 2 to 900, high byte then low byte. One byte is
/// too coarse: the picture tears when the camera moves.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 16 bits first"
)]
fn encode_depth(distance: f32) -> Rgb<u8> {
    let depth = (distance / 2.0).ln() / 450f32.ln();
    let [high, low] = ((depth.clamp(0.0, 1.0) * 65_535.0) as u16).to_be_bytes();
    Rgb([high, low, 0])
}

/// Square roots keep detail in the dark parts. The page squares them again.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to a byte first"
)]
fn encode(value: Vec3) -> Rgb<u8> {
    let bytes = value.clamp(Vec3::ZERO, Vec3::ONE).map(f32::sqrt) * 255.0;
    Rgb(bytes.round().to_array().map(|byte| byte as u8))
}

#[allow(clippy::cast_precision_loss, reason = "there are only a few samples")]
fn average(place: &Place, x: f32, y: f32, width: f32, height: f32) -> Light {
    let samples = SAMPLES * SAMPLES;
    let mut total = Light {
        distance: f32::MAX,
        ..Light::default()
    };
    let mut middle = Vec3::ZERO;
    for sample in 0..samples {
        let within = |step: u32| (step as f32 + 0.5) / SAMPLES as f32;
        let (dx, dy) = (within(sample % SAMPLES), within(sample / SAMPLES));
        let across = ((x + dx) / width - CENTRE) * ASPECT;
        let up = 0.5 - (y + dy) / height;
        let ray = vec3(across, up, FOCAL).normalize();
        let (sin, cos) = PITCH.sin_cos();
        let ray = vec3(ray.x, ray.y * cos + ray.z * sin, ray.z * cos - ray.y * sin);
        total = total + place.light(EYE, ray);
        middle += ray;
    }
    let mut light = total * (1.0 / samples as f32);
    // Shafts are soft, so one sample does for the whole pixel.
    place.add_shafts(&mut light, EYE, middle.normalize(), random(x, y * 1.3));
    light
}
