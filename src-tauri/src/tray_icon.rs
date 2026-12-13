//! A separate alpha-transparent tray glyph; the app/installer icon stays intact.
use tauri::image::Image;

pub fn sun(system_light: bool) -> Image<'static> {
    let tone = if system_light { 0 } else { 255 };
    const SIZE: u32 = 32;
    const SAMPLES: u32 = 4;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut covered = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32 - 16.0;
                    let py = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32 - 16.0;
                    let ring = ((px * px + py * py).sqrt() - 6.0).abs() <= 1.0;
                    let ray = (0..8).any(|index| {
                        let angle = index as f32 * std::f32::consts::FRAC_PI_4;
                        let along = px * angle.cos() + py * angle.sin();
                        let across = -px * angle.sin() + py * angle.cos();
                        let end_distance = along - along.clamp(10.0, 13.5);
                        across * across + end_distance * end_distance <= 0.85 * 0.85
                    });
                    if ring || ray {
                        covered += 1;
                    }
                }
            }
            let alpha = (covered * 255 / (SAMPLES * SAMPLES)) as u8;
            if alpha == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                rgba.extend_from_slice(&[tone, tone, tone, alpha]);
            }
        }
    }
    Image::new_owned(rgba, SIZE, SIZE)
}
