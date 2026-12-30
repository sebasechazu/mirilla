//! Las cinco escenas que vienen hechas: sus imágenes, dónde va cada fuente y sus textos.
//!
//! Cada imagen es un dibujo de 320×180 guardado dentro del programa; al usarla se escribe
//! agrandada ocho veces (2560×1440) en la carpeta de datos, porque la fuente Imagen lee un archivo.
//! El texto no está dibujado: son fuentes de Texto, para que cada uno escriba lo suyo.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::camera::Place;
use crate::i18n::tr;
use crate::scene::{LayerKind, Scene, TextItem, TextSource, Transform};

/// La letra de los títulos, incluida en el programa (`overlay` la carga).
pub const TITLE_FONT: &str = "Jersey 15";
/// La letra de píxeles de los títulos, adentro del programa.
pub const TITLE_FONT_FILE: &[u8] = include_bytes!("../assets/fonts/Jersey15-Regular.ttf");

const SCALE: u32 = 8;
/// Las medidas de las posiciones de abajo.
const REFERENCE: (u32, u32) = (1920, 1080);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SceneArt {
    Starting,
    Gameplay,
    Chatting,
    Brb,
    Ending,
}

impl SceneArt {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Starting => include_bytes!("../assets/escenas/empezamos-pronto.png"),
            Self::Gameplay => include_bytes!("../assets/escenas/juego.png"),
            Self::Chatting => include_bytes!("../assets/escenas/solo-charlando.png"),
            Self::Brb => include_bytes!("../assets/escenas/ahora-vuelvo.png"),
            Self::Ending => include_bytes!("../assets/escenas/terminamos.png"),
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::Starting => "empezamos-pronto.png",
            Self::Gameplay => "juego.png",
            Self::Chatting => "solo-charlando.png",
            Self::Brb => "ahora-vuelvo.png",
            Self::Ending => "terminamos.png",
        }
    }

    /// Dónde queda su archivo.
    pub fn path(self) -> PathBuf {
        let data = crate::config::path().and_then(Path::parent).map_or_else(std::env::temp_dir, Path::to_path_buf);
        data.join("escenas").join(self.file_name())
    }

    /// El hueco de la cámara en la imagen, si tiene.
    pub fn camera_place(self) -> Option<Place> {
        let (left, top, width, height) = match self {
            Self::Gameplay => (1380.0, 762.0, 480.0, 270.0),
            Self::Chatting => (72.0, 72.0, 1056.0, 594.0),
            Self::Starting | Self::Brb | Self::Ending => return None,
        };
        Some(Place::at(REFERENCE, (left, top), (width, height)))
    }

    /// El título y la frase, ya ubicados. La escena de juego no lleva texto.
    pub fn texts(self) -> Vec<(TextItem, Transform)> {
        // (texto, tamaño de letra, x, y, ancho, alto) sobre 1920×1080.
        let (title, line) = match self {
            Self::Starting => (
                (tr!("EMPEZAMOS\nPRONTO", "STARTING\nSOON"), 180.0, 40.0, 60.0, 820.0, 380.0),
                (tr!("Ponete cómodo, ya arranca", "Get comfy, it is about to start"), 68.0, 51.0, 441.0, 640.0, 86.0),
            ),
            Self::Gameplay => return Vec::new(),
            Self::Chatting => (
                (tr!("SOLO\nCHARLANDO", "JUST\nCHATTING"), 130.0, 487.0, 688.0, 550.0, 290.0),
                (tr!("Contame cómo va tu día", "Tell me about your day"), 68.0, 493.0, 978.0, 620.0, 86.0),
            ),
            Self::Brb => (
                (tr!("AHORA\nVUELVO", "BE RIGHT\nBACK"), 180.0, 40.0, 63.0, 640.0, 380.0),
                (tr!("No te vayas, es un ratito", "Do not go, it will be quick"), 68.0, 51.0, 441.0, 640.0, 86.0),
            ),
            Self::Ending => (
                (tr!("TERMINAMOS", "THE END"), 220.0, 38.0, 64.0, 1040.0, 240.0),
                (tr!("Gracias por pasar.\nNos vemos en la próxima", "Thanks for stopping by.\nSee you next time"), 68.0, 51.0, 298.0, 680.0, 154.0),
            ),
        };
        let item = |(text, font_size, x, y, w, h): (&str, f32, f32, f32, f32, f32), outline: f32, outline_color: [u8; 4]| {
            let item = TextItem {
                source: TextSource::Static(text.to_owned()),
                font_size,
                font_family: TITLE_FONT.to_owned(),
                bold: false,
                color: [0xC0, 0xF7, 0xFF, 255],
                outline,
                outline_color,
                padding: 0.0,
                ..TextItem::default()
            };
            let (cw, ch) = (REFERENCE.0 as f32, REFERENCE.1 as f32);
            (item, Transform::at(x / cw, y / ch, w / cw, h / ch))
        };
        vec![item(title, 8.0, [0xE8, 0x35, 0x9A, 255]), item(line, 3.0, [0x14, 0x0D, 0x33, 255])]
    }

    /// Escribe su imagen en `path`, agrandada.
    fn write(self, path: &Path) -> Result<(), String> {
        let small = crate::overlay::decode_image(std::io::Cursor::new(self.bytes()))?;
        let (width, height) = (small.width * SCALE, small.height * SCALE);
        let mut big = Vec::with_capacity(width as usize * height as usize * 4);
        for row in small.rgba.chunks_exact(small.width as usize * 4) {
            let wide: Vec<u8> = row.as_chunks::<4>().0.iter().flat_map(|pixel| pixel.repeat(SCALE as usize)).collect();
            for _ in 0..SCALE {
                big.extend_from_slice(&wide);
            }
        }
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().and_then(|mut writer| writer.write_image_data(&big)).map_err(|e| e.to_string())?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, file).map_err(|e| e.to_string())
    }
}

/// Deja en la carpeta de datos las imágenes hechas que usan las `scenes`. Una escena traída de
/// otra PC apunta a una carpeta que no está: pasa a la de esta.
pub fn ensure_files(scenes: &mut [Scene]) {
    for item in scenes.iter_mut().flat_map(|s| &mut s.items) {
        let LayerKind::Image(image) = &mut item.kind else { continue };
        let Some(art) = image.art else { continue };
        let wanted = art.path();
        if image.path != wanted && !image.path.exists() {
            image.path = wanted.clone();
        }
        if image.path == wanted
            && !wanted.exists()
            && let Err(e) = art.write(&wanted)
        {
            // La fuente avisa que no pudo leer la imagen.
            eprintln!("{}: {e}", wanted.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_is_written_eight_times_as_big() {
        let folder = std::env::temp_dir().join(format!("mirilla-art-{}", std::process::id()));
        for art in [SceneArt::Starting, SceneArt::Gameplay, SceneArt::Chatting, SceneArt::Brb, SceneArt::Ending] {
            let path = folder.join(art.file_name());
            art.write(&path).unwrap();
            let picture = crate::overlay::load_image(&path).unwrap();
            assert_eq!((picture.width, picture.height), (2560, 1440), "{art:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
