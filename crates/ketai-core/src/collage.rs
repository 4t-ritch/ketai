//! Caratula de una playlist sin imagen propia: collage 2x2 con las portadas
//! de las 4 canciones agregadas mas recientemente, o la portada de la mas
//! reciente si no se juntan 4 distintas. Todos los clientes la ven igual.

use image::{DynamicImage, GenericImageView, RgbImage, imageops::FilterType};

/// Lado del JPEG que se genera, en pixeles.
pub const SIDE: u32 = 720;

/// Canciones que se miran como maximo, por si algunas no tienen portada o
/// repiten la misma imagen.
pub const LOOK_AT: usize = 12;

/// Arma la caratula. `covers` son los bytes de las portadas (JPEG, PNG o
/// WebP), de la cancion mas reciente a la mas vieja. Las que no se pueden
/// leer se saltan, y tambien las casi iguales a una ya elegida: versiones
/// de la misma cancion (slowed, remix) suelen traer la misma imagen.
/// Devuelve el JPEG, o `None` si ninguna portada sirve.
pub fn playlist_collage<'a>(covers: impl IntoIterator<Item = &'a [u8]>) -> Option<Vec<u8>> {
  let mut picked: Vec<(DynamicImage, [u8; 64])> = Vec::new();
  for bytes in covers.into_iter().take(LOOK_AT) {
    let Ok(img) = image::load_from_memory(bytes) else { continue };
    let img = center_square(img);
    let print = fingerprint(&img);
    if picked.iter().any(|(_, p)| similar(p, &print)) {
      continue;
    }
    picked.push((img, print));
    if picked.len() == 4 {
      break;
    }
  }
  let out = match picked.len() {
    0 => return None,
    // Si no hay 4, una sola (la mas reciente) para que se vea pareja.
    1..=3 => picked[0].0.resize_exact(SIDE, SIDE, FilterType::Lanczos3).to_rgb8(),
    _ => {
      let half = SIDE / 2;
      let mut canvas = RgbImage::new(SIDE, SIDE);
      for (i, (img, _)) in picked.iter().enumerate() {
        let tile = img.resize_exact(half, half, FilterType::Lanczos3).to_rgb8();
        image::imageops::replace(&mut canvas, &tile, i64::from(i as u32 % 2 * half), i64::from(i as u32 / 2 * half));
      }
      canvas
    }
  };
  let mut jpeg = Vec::new();
  let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90);
  enc.encode_image(&DynamicImage::ImageRgb8(out)).ok()?;
  Some(jpeg)
}

fn center_square(img: DynamicImage) -> DynamicImage {
  let (w, h) = img.dimensions();
  let s = w.min(h);
  if w == h { img } else { img.crop_imm((w - s) / 2, (h - s) / 2, s, s) }
}

/// Huella chica (8x8 en gris) para detectar portadas iguales.
fn fingerprint(img: &DynamicImage) -> [u8; 64] {
  let small = img.resize_exact(8, 8, FilterType::Triangle).to_rgb8();
  let mut out = [0u8; 64];
  for (i, p) in small.pixels().enumerate() {
    let [r, g, b] = p.0;
    out[i] = ((u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10) as u8;
  }
  out
}

/// Diferencia media menor a 12 niveles de gris: la misma imagen.
fn similar(a: &[u8; 64], b: &[u8; 64]) -> bool {
  let sum: u32 = a.iter().zip(b).map(|(x, y)| u32::from(x.abs_diff(*y))).sum();
  sum / 64 < 12
}

#[cfg(test)]
mod tests {
  use super::*;
  use image::{ImageFormat, Rgb};

  /// PNG de un color, con una mitad distinta para que las huellas difieran.
  fn png(w: u32, h: u32, a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |x, _| if x < w / 2 { Rgb(a) } else { Rgb(b) });
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img).write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
  }

  fn decode(jpeg: &[u8]) -> RgbImage {
    image::load_from_memory(jpeg).unwrap().to_rgb8()
  }

  fn near(p: &Rgb<u8>, c: [u8; 3]) -> bool {
    p.0.iter().zip(c).all(|(x, y)| x.abs_diff(y) < 24)
  }

  const RED: [u8; 3] = [220, 20, 20];
  const GREEN: [u8; 3] = [20, 200, 20];
  const BLUE: [u8; 3] = [20, 20, 220];
  const WHITE: [u8; 3] = [240, 240, 240];
  const BLACK: [u8; 3] = [10, 10, 10];

  #[test]
  fn four_distinct_covers_make_a_two_by_two_grid_in_order() {
    let covers = [png(100, 100, RED, BLACK), png(100, 100, GREEN, WHITE), png(100, 100, BLUE, BLACK), png(100, 100, WHITE, BLACK)];
    let out = decode(&playlist_collage(covers.iter().map(Vec::as_slice)).unwrap());
    assert_eq!(out.dimensions(), (SIDE, SIDE));
    let q = SIDE / 8;
    assert!(near(out.get_pixel(q, q), RED));
    assert!(near(out.get_pixel(SIDE / 2 + q, q), GREEN));
    assert!(near(out.get_pixel(q, SIDE / 2 + q), BLUE));
    assert!(near(out.get_pixel(SIDE / 2 + q, SIDE / 2 + q), WHITE));
  }

  #[test]
  fn fewer_than_four_distinct_uses_only_the_most_recent() {
    // La segunda es la misma imagen que la primera: no cuenta.
    let covers = [png(100, 100, RED, BLACK), png(100, 100, RED, BLACK), png(100, 100, GREEN, WHITE)];
    let out = decode(&playlist_collage(covers.iter().map(Vec::as_slice)).unwrap());
    assert_eq!(out.dimensions(), (SIDE, SIDE));
    assert!(near(out.get_pixel(SIDE / 8, SIDE / 2), RED));
    assert!(near(out.get_pixel(SIDE - SIDE / 8, SIDE / 2), BLACK));
  }

  #[test]
  fn wide_covers_are_cropped_to_the_center_square() {
    // 300x100: la mitad izquierda roja y la derecha verde; el centro cuadrado
    // toma 100 px del medio, que tienen las dos.
    let out = decode(&playlist_collage([png(300, 100, RED, GREEN).as_slice()]).unwrap());
    assert!(near(out.get_pixel(SIDE / 8, SIDE / 2), RED));
    assert!(near(out.get_pixel(SIDE - SIDE / 8, SIDE / 2), GREEN));
  }

  #[test]
  fn unreadable_covers_are_skipped_and_none_without_any() {
    assert!(playlist_collage([b"not an image".as_slice()]).is_none());
    assert!(playlist_collage(std::iter::empty()).is_none());
    assert!(playlist_collage([b"junk".as_slice(), png(10, 10, RED, RED).as_slice()]).is_some());
  }
}
