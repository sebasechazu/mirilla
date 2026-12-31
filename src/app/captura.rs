//! Imágenes de Mirilla con datos de ejemplo, para ponerlas al lado de `docs/maqueta.html`: la
//! pantalla grande, la ventanita y los Ajustes, dibujados por el mismo código que usa el programa,
//! sin ventana ni placa de video.
//!
//! Se guardan en la carpeta que diga `MIRILLA_SHOTS`; sin ella solo se comprueba que todo se dibuja:
//! `set MIRILLA_SHOTS=C:\capturas && cargo test captura`.

use std::collections::HashMap;

use eframe::egui::epaint::{ImageDelta, Primitive, Vertex};

use super::main_ui::{CategoryDraft, Moment, category_draft_id};
use super::overlay_ui::{BarView, OverlayState, Signs};
use super::settings_ui::advanced_id;
use super::*;
use crate::config::{Destination, GAME_AUDIO};
use crate::scene::{CaptureItem, IdSource, LayerKind, Scene, TextItem, TextSource, Transform, WebcamItem};
use crate::twitch::{AlertKind, Category, ChatMessage, SignIn};

/// Una imagen en memoria, con el color ya multiplicado por su opacidad, como lo mezcla egui.
struct Picture {
    size: [usize; 2],
    pixels: Vec<[f32; 4]>,
}

impl Picture {
    fn new(size: [usize; 2], color: Color32) -> Self {
        Self { size, pixels: vec![rgba(color); size[0] * size[1]] }
    }

    fn update(&mut self, delta: &ImageDelta) {
        let egui::ImageData::Color(image) = &delta.image;
        let [w, h] = image.resolution();
        let [x, y] = delta.pos.unwrap_or([0, 0]);
        if delta.pos.is_none() {
            *self = Self::new([w, h], Color32::TRANSPARENT);
        }
        for row in 0..h {
            for col in 0..w {
                self.pixels[(y + row) * self.size[0] + x + col] = rgba(image.pixels()[row * w + col]);
            }
        }
    }

    /// El color en `uv`, entre los cuatro píxeles más cercanos.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let [w, h] = self.size;
        let (x, y) = ((u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32), (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.pixels[y.min(h - 1) * w + x.min(w - 1)];
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    }

    /// Un triángulo de egui, recortado a `clip` (píxeles).
    fn triangle(&mut self, [a, b, c]: [&Vertex; 3], ppp: f32, clip: [usize; 4], texture: &Picture) {
        let p = |v: &Vertex| (v.pos.x * ppp, v.pos.y * ppp);
        let (pa, mut pb, mut pc) = (p(a), p(b), p(c));
        let (mut b, mut c) = (b, c);
        let cross = |a: (f32, f32), b: (f32, f32), q: (f32, f32)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
        let mut area = cross(pa, pb, pc);
        if area < 0.0 {
            (pb, pc, b, c, area) = (pc, pb, c, b, -area);
        }
        if area < 1e-9 {
            return;
        }
        // Un píxel justo en un borde es de un solo triángulo.
        let own = |a: (f32, f32), b: (f32, f32)| (a.1 == b.1 && b.0 > a.0) || b.1 < a.1;
        let edges = [(pb, pc), (pc, pa), (pa, pb)];
        let owns = edges.map(|(a, b)| own(a, b));
        let (colors, uvs) = ([a, b, c].map(|v| rgba(v.color)), [a.uv, b.uv, c.uv]);
        let low = |f: fn(&(f32, f32)) -> f32, from: usize| [pa, pb, pc].iter().map(f).fold(f32::MAX, f32::min).floor().max(from as f32) as usize;
        let high = |f: fn(&(f32, f32)) -> f32, to: usize| [pa, pb, pc].iter().map(f).fold(f32::MIN, f32::max).ceil().clamp(0.0, to as f32) as usize;
        for y in low(|p| p.1, clip[1])..high(|p| p.1, clip[3]) {
            for x in low(|p| p.0, clip[0])..high(|p| p.0, clip[2]) {
                let q = (x as f32 + 0.5, y as f32 + 0.5);
                let w = edges.map(|(a, b)| cross(a, b, q));
                if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !owns[i])) {
                    continue;
                }
                let w = w.map(|w| w / area);
                let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| w[i] * f(i)).sum::<f32>();
                let texel = texture.sample(mix(&|i| uvs[i].x), mix(&|i| uvs[i].y));
                let color: [f32; 4] = std::array::from_fn(|n| texel[n] * mix(&|i| colors[i][n]));
                let under = &mut self.pixels[y * self.size[0] + x];
                *under = std::array::from_fn(|n| color[n] + under[n] * (1.0 - color[3]));
            }
        }
    }

    fn save(&self, path: &Path) {
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut encoder = png::Encoder::new(file, self.size[0] as u32, self.size[1] as u32);
        encoder.set_color(png::ColorType::Rgba);
        let bytes: Vec<u8> = self.pixels.iter().flat_map(|p| p.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)).collect();
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}

fn rgba(c: Color32) -> [f32; 4] {
    c.to_array().map(|v| f32::from(v) / 255.0)
}

/// Una pantalla de mentira donde se dibuja Mirilla.
struct Stage {
    ctx: egui::Context,
    textures: HashMap<egui::TextureId, Picture>,
    time: f64,
    /// El idioma es uno para todo el programa: mientras se dibuja, ninguna otra prueba lo cambia.
    _language: std::sync::MutexGuard<'static, ()>,
}

impl Stage {
    fn new() -> Self {
        let language = crate::i18n::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set(crate::i18n::Language::Spanish);
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        Self { ctx, textures: HashMap::new(), time: 0.0, _language: language }
    }

    /// Un cuadro de `size` puntos: lo que se dibujó, y los textos con su lugar.
    fn frame(&mut self, size: Vec2, ppp: f32, events: Vec<egui::Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        self.time += 0.5;
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(self.time), events, ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        let mut output = self.ctx.run_ui(input, draw);
        for (id, deltas) in std::mem::take(&mut output.textures_delta.set) {
            let texture = self.textures.entry(id).or_insert_with(|| Picture::new([1, 1], Color32::WHITE));
            deltas.iter().for_each(|delta| texture.update(delta));
        }
        output.textures_delta.clear();
        output
    }

    fn picture(&self, output: egui::FullOutput, size: Vec2, ppp: f32) -> Picture {
        let pixels = [(size.x * ppp).round() as usize, (size.y * ppp).round() as usize];
        let mut picture = Picture::new(pixels, colors().back);
        for shape in self.ctx.tessellate(output.shapes, ppp) {
            let Primitive::Mesh(mesh) = &shape.primitive else { continue };
            let Some(texture) = self.textures.get(&mesh.texture_id) else { continue };
            let edge = |v: f32, most: usize| (v * ppp).round().clamp(0.0, most as f32) as usize;
            let r = shape.clip_rect;
            let clip = [edge(r.min.x, pixels[0]), edge(r.min.y, pixels[1]), edge(r.max.x, pixels[0]), edge(r.max.y, pixels[1])];
            for t in mesh.indices.as_chunks::<3>().0 {
                picture.triangle(t.map(|i| &mesh.vertices[i as usize]), ppp, clip, texture);
            }
        }
        picture
    }
}

/// Dónde guardar las imágenes, si se pidió.
fn folder() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("MIRILLA_SHOTS").filter(|dir| !dir.is_empty())?);
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}

fn texts(output: &egui::FullOutput) -> Vec<(String, Rect)> {
    let mut texts = Vec::new();
    let mut pending: Vec<&egui::Shape> = output.shapes.iter().map(|c| &c.shape).collect();
    while let Some(shape) = pending.pop() {
        match shape {
            egui::Shape::Vec(inner) => pending.extend(inner),
            egui::Shape::Text(t) => texts.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => {}
        }
    }
    texts
}

/// Lo mismo que muestra la maqueta: dos escenas, sus fuentes, y Twitch y YouTube marcados.
fn example(ctx: &egui::Context) -> App {
    let mut app = tests::test_app();
    app.ctx = ctx.clone();
    let mut ids = IdSource::after(&[]);
    let text = |text: &str| LayerKind::Text(TextItem { source: TextSource::Static(text.into()), ..TextItem::default() });
    let mut playing = Scene { name: "Jugando".into(), items: Vec::new() };
    playing.add(&mut ids, LayerKind::Window(CaptureItem { label: "Veloren".into(), ..CaptureItem::default() }), Transform::default());
    let place = Place { x: 0.98, y: 0.95, width: 0.25 };
    let camera = playing.add(&mut ids, LayerKind::Webcam(WebcamItem { name: "Cámara".into(), place, ..WebcamItem::default() }), Transform::default());
    playing.add(&mut ids, LayerKind::Alerts, Transform::at(0.36, 0.04, 0.28, 0.11));
    let title = playing.add(&mut ids, text("Arrancamos en un rato"), Transform::at(0.05, 0.8, 0.3, 0.1));
    playing.find_mut(title).unwrap().visible = false;
    let mut chatting = Scene { name: "Charla".into(), items: Vec::new() };
    chatting.add(&mut ids, text("Charla"), Transform::at(0.05, 0.8, 0.3, 0.1));
    app.config.scenes = vec![playing, chatting];
    app.config.stream.key = "clave".into();
    *app.config.stream.target_mut(Destination::YouTube).1 = "clave".into();
    app.config.stream.stream_to(Destination::YouTube, true);
    app.config.auto_record_when_streaming = true;
    (app.config.resolution, app.config.fps) = (Resolution::P1080, 60);
    app.config.output_dir = PathBuf::from(r"C:\Users\Sol\Videos\Mirilla");
    (app.config.system_audio, app.config.mic) = (true, true);
    (app.config.system_volume, app.config.mic_volume) = (1.3, 1.55);
    app.system = Some(Input::idle(InputKind::System));
    app.mic = Some(Input::idle(InputKind::Microphone));
    app.selected = Some(SourceId::Window(1));
    app.texture = Some(ctx.load_texture("preview", game(), TextureOptions::LINEAR));
    *app.telemetry.disk_free.lock().unwrap() = Some(121 * GIB);
    app.scene_ui.selected = Some(camera);
    app.scene_ui.pushed = Some(app.build_composition());
    app
}

/// El juego de la maqueta, con una cámara de mentira.
fn game() -> egui::ColorImage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/images/veloren-hunt-for-treasures.jpg");
    let (w, h) = (1280, 720);
    let Ok(picture) = image::open(path) else { return egui::ColorImage::filled([w, h], colors().lit) };
    let picture = picture.resize_exact(w as u32, h as u32, image::imageops::FilterType::Triangle).to_rgb8();
    let mut out = egui::ColorImage::from_rgb([w, h], &picture);
    // Donde la pone `example`: un cuarto del ancho, abajo a la derecha.
    let (cw, ch) = (320, 240);
    let margin = 14.0;
    let left = (margin + 0.98 * ((w - cw) as f32 - 2.0 * margin)) as usize;
    let top = (margin + 0.95 * ((h - ch) as f32 - 2.0 * margin)) as usize;
    for y in 0..ch {
        for x in 0..cw {
            let (dx, dy) = (x as f32 - 160.0, y as f32 - 100.0);
            let head = (dx / 44.0).powi(2) + (dy / 53.0).powi(2) < 1.0;
            let body = (dx / 112.0).powi(2) + ((y as f32 - 240.0) / 80.0).powi(2) < 1.0;
            out.pixels_mut()[(top + y) * w + left + x] = if head || body { colors().card } else { colors().lit };
        }
    }
    out
}

fn moment(on: bool) -> Moment {
    Moment { on, streaming: on, recording: on, label: if on { "En vivo 00:12:34".into() } else { String::new() }, healthy: true, ..Moment::default() }
}

/// Dibuja la pantalla grande unos cuadros, hasta que cada cosa queda en su lugar.
fn big(stage: &mut Stage, app: &mut App, size: Vec2, name: &str) -> Vec<(String, Rect)> {
    big_at(stage, app, size, 1.0, name)
}

/// `big`, con `ppp` píxeles por punto.
fn big_at(stage: &mut Stage, app: &mut App, size: Vec2, ppp: f32, name: &str) -> Vec<(String, Rect)> {
    let frame = eframe::Frame::_new_kittest();
    let mut draw = |stage: &mut Stage| {
        stage.frame(size, ppp, Vec::new(), |ui| {
            app.main_screen(ui);
            let ctx = ui.ctx().clone();
            app.properties_window(&ctx);
            app.channel_window(&ctx);
            app.stats_window(&ctx);
            app.category_window(&ctx);
            app.settings_dialog(&ctx, &frame);
            app.confirm_dialog(&ctx);
        })
    };
    for _ in 0..3 {
        draw(stage);
    }
    let output = draw(stage);
    let texts = texts(&output);
    if let Some(dir) = folder() {
        stage.picture(output, size, ppp).save(&dir.join(format!("{name}.png")));
    }
    texts
}

fn find(texts: &[(String, Rect)], wanted: &str) -> Rect {
    texts.iter().find(|(text, _)| text == wanted).unwrap_or_else(|| panic!("no «{wanted}» in {texts:?}")).1
}

/// El tamaño de la pantalla grande en las imágenes de la maqueta.
const PAGE: Vec2 = vec2(1201.0, 753.0);

#[test]
fn captura_de_la_pantalla_grande() {
    let mut stage = Stage::new();
    let mut app = example(&stage.ctx);
    app.overlay.pretend = Some(moment(false));
    let ready = big(&mut stage, &mut app, PAGE, "grande");
    for text in ["Mirilla", "Se oculta al grabar o transmitir", "Escena", "Jugando", "Fuentes", "Cámara", "Audio", "Silenciar", "Empezar a transmitir", "Solo grabar", "Twitch", "YouTube", "Probar mi PC"] {
        assert!(PAGE.to_pos2().max(find(&ready, text).max) == PAGE.to_pos2(), "«{text}» fits");
    }
    // Más grande y más chica, entra igual.
    big(&mut stage, &mut app, vec2(1600.0, 900.0), "grande-ancha");
    let small = big(&mut stage, &mut app, MIN_WINDOW, "grande-minima");
    assert!(find(&small, "Probar mi PC").bottom() < MIN_WINDOW.y);
    app.overlay.pretend = Some(moment(true));
    let live = big(&mut stage, &mut app, PAGE, "grande-en-vivo");
    find(&live, "Volver a la ventanita");
    find(&live, "En vivo 00:12:34");
    app.confirm = Some(Confirm::StopStream);
    big(&mut stage, &mut app, PAGE, "pregunta");
    (app.confirm, app.overlay.pretend) = (None, Some(moment(false)));
    // Sin nada marcado y sin fuentes.
    app.config.stream.stream_to(Destination::Twitch, false);
    app.config.stream.stream_to(Destination::YouTube, false);
    app.config.scenes[0].items.clear();
    (app.scene_ui.selected, app.selected, app.texture) = (None, None, None);
    let empty = big(&mut stage, &mut app, PAGE, "grande-vacia");
    find(&empty, "Elegí Twitch o YouTube");
    find(&empty, "Agregar una fuente");
}

/// `example`, con la cuenta de Twitch conectada y un canal con título y categoría.
fn connected(ctx: &egui::Context) -> App {
    let mut app = example(ctx);
    app.overlay.pretend = Some(moment(false));
    app.config.stream.stream_to(Destination::Twitch, true);
    let twitch = &mut app.config.twitch;
    (twitch.login, twitch.user_id, twitch.access_token, twitch.can_set_category) = ("lucho_mdz".into(), "1".into(), "a".into(), true);
    app.twitch_state.title = Some(TITLE.into());
    app.twitch_state.category = Some(Category { id: "1".into(), name: "Aventuras".into() });
    app
}

const TITLE: &str = "Buscando tesoros con ustedes";

/// El título y la categoría del canal en la pantalla grande, y la ventana para buscar otra.
#[test]
fn captura_del_titulo_y_la_categoria() {
    let mut stage = Stage::new();
    let mut app = connected(&stage.ctx);
    let ready = big(&mut stage, &mut app, PAGE, "titulo");
    let (title, category) = (find(&ready, TITLE), find(&ready, "Aventuras"));
    assert!(title.right() < category.left() && (title.center().y - category.center().y).abs() < 2.0, "uno al lado del otro: {title:?} {category:?}");
    find(&ready, "Título del stream");
    find(&ready, "Categoría");
    // La imagen del README y de docs/index.html (mirilla-pantalla-grande.png), más nítida.
    big_at(&mut stage, &mut app, PAGE, 1.5, "portada");
    // En la ventana más chica entra todo, también con un problema a la vista.
    app.title.trouble = Some(title_ui::TitleTrouble::Changed("Hoy arrancamos más tarde".into()));
    for (size, name) in [(PAGE, "titulo-cambiado"), (MIN_WINDOW, "titulo-minima")] {
        let texts = big(&mut stage, &mut app, size, name);
        for text in ["Poner el mío", "Dejar el de Twitch", "Empezar a transmitir"] {
            assert!(find(&texts, text).bottom() < size.y - 8.0, "«{text}» fits in {size:?}");
        }
    }
    app.title.trouble = None;
    app.title.saved(TITLE);
    find(&big(&mut stage, &mut app, PAGE, "titulo-guardado"), "Guardado");
    app.overlay.pretend = Some(moment(true));
    find(&big(&mut stage, &mut app, PAGE, "titulo-en-vivo"), TITLE);
    // Los emojis salen de las letras de Windows, que se leen recién acá.
    app.twitch_state.title = Some("¡Ñandúes! 🎮🔥 ¿Llegamos? 🏆 😀".into());
    big(&mut stage, &mut app, PAGE, "titulo-emojis");
    app.twitch_state.title = Some(TITLE.into());
    app.overlay.pretend = Some(moment(false));
    // La ventana de búsqueda, con tres resultados puestos a mano: no se busca nada.
    stage.ctx.data_mut(|d| d.insert_temp(category_draft_id(), CategoryDraft { open: true, text: "val".into(), typed_at: 0.0, searched: "val".into() }));
    app.twitch_state.found = ["Valle", "Valheim", "Valley"].map(|name| Category { id: "1".into(), name: name.into() }).to_vec();
    let window = big(&mut stage, &mut app, PAGE, "categoria-busqueda");
    for name in ["Categoría de Twitch", "Valheim", "Valley"] {
        find(&window, name);
    }
    stage.ctx.data_mut(|d| d.insert_temp(category_draft_id(), CategoryDraft::default()));
    // Sin leer todavía, sin conexión, sin el permiso y sin cuenta.
    app.twitch_state.title = None;
    find(&big(&mut stage, &mut app, PAGE, "titulo-buscando"), "Buscando…");
    app.twitch_state.category_error = Some("sin conexión".into());
    find(&big(&mut stage, &mut app, PAGE, "titulo-sin-conexion"), "No se pudo leer. Tocá para reintentar");
    app.config.twitch.can_set_category = false;
    find(&big(&mut stage, &mut app, PAGE, "titulo-sin-permiso"), "Conectá Twitch de nuevo para cambiarlos");
    app.config.twitch.sign_out();
    find(&big(&mut stage, &mut app, PAGE, "titulo-sin-cuenta"), "Conectá tu cuenta de Twitch para ponerlos");
    crate::i18n::set(crate::i18n::Language::English);
    app.config.twitch = connected(&stage.ctx).config.twitch;
    (app.twitch_state.title, app.twitch_state.category_error) = (Some(TITLE.into()), None);
    find(&big(&mut stage, &mut app, MIN_WINDOW, "titulo-ingles"), "Stream title");
    crate::i18n::set(crate::i18n::Language::Spanish);
}

/// Escribir el título con el teclado: Enter o salir del campo lo mandan, y Escape no.
#[test]
fn el_titulo_se_escribe_en_la_pantalla_grande() {
    use crate::twitch::ChannelAsk;
    let mut stage = Stage::new();
    let mut app = connected(&stage.ctx);
    let mut frame = |app: &mut App, events: Vec<egui::Event>| texts(&stage.frame(PAGE, 1.0, events, |ui| app.main_screen(ui)));
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        [vec![egui::Event::PointerMoved(at), button(true)], vec![button(false)]]
    };
    let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
    let text = |text: &str| vec![egui::Event::Text(text.into())];
    let sent = |app: &mut App| match app.title.next_ask() {
        Some(ChannelAsk::SetTitle { to, seen }) => Some((to, seen.unwrap_or_default())),
        None => None,
        other => panic!("{other:?}"),
    };
    for _ in 0..3 {
        frame(&mut app, Vec::new());
    }
    let shown = frame(&mut app, Vec::new());
    let (field, elsewhere) = (find(&shown, TITLE), find(&shown, "Destinos"));
    // Un clic en el campo, y el cursor al final.
    let into: Vec<_> = click(pos2(field.left() + 40.0, field.center().y)).into_iter().chain([key(egui::Key::End)]).collect();

    into.iter().for_each(|events| drop(frame(&mut app, events.clone())));
    for letter in [" ", "ñ", "🎮"] {
        frame(&mut app, text(letter));
        assert!(sent(&mut app).is_none(), "no con cada tecla");
    }
    let wanted = format!("{TITLE} ñ🎮");
    find(&frame(&mut app, Vec::new()), &format!("Enter guarda · {}/140", wanted.chars().count()));
    frame(&mut app, key(egui::Key::Enter));
    assert_eq!(sent(&mut app), Some((wanted.clone(), TITLE.into())));
    find(&frame(&mut app, Vec::new()), "Guardando…");
    // Llega la respuesta.
    let (worker, says) = crate::twitch::TwitchWorker::pretend();
    app.twitch_channel = Some(worker);
    says.send(crate::twitch::TwitchEvent::TitleSaved(wanted.clone())).unwrap();
    app.poll_twitch();
    assert!(app.twitch_channel.is_none());
    find(&frame(&mut app, Vec::new()), "Guardado");
    assert_eq!(app.twitch_state.title.as_deref(), Some(wanted.as_str()));
    assert_eq!(app.twitch_state.category.as_ref().unwrap().name, "Aventuras", "la categoría no cambia");

    // Escape deja el que estaba.
    into.iter().for_each(|events| drop(frame(&mut app, events.clone())));
    frame(&mut app, text("no"));
    frame(&mut app, key(egui::Key::Escape));
    frame(&mut app, Vec::new());
    assert!(sent(&mut app).is_none() && app.title.text == wanted);

    // Tocar en otro lado también guarda; entrar y salir sin escribir, no.
    into.iter().for_each(|events| drop(frame(&mut app, events.clone())));
    frame(&mut app, text("!"));
    for events in click(elsewhere.center()) {
        frame(&mut app, events);
    }
    frame(&mut app, Vec::new());
    assert_eq!(sent(&mut app).unwrap().0, format!("{wanted}!"));
    app.title.saved(&format!("{wanted}!"));
    app.twitch_state.title = Some(format!("{wanted}!"));
    into.iter().for_each(|events| drop(frame(&mut app, events.clone())));
    for events in click(elsewhere.center()) {
        frame(&mut app, events);
    }
    assert!(sent(&mut app).is_none());

    // Empezar con una tecla, con el título a medio guardar: se manda igual.
    into.iter().for_each(|events| drop(frame(&mut app, events.clone())));
    frame(&mut app, text("?"));
    let ctx = app.ctx.clone();
    app.leave_title(&ctx);
    assert_eq!(sent(&mut app).unwrap().0, format!("{wanted}!?"));
}

/// Muchas escenas: se abre la lista, están todas, y se elige una que con botones no entraba.
#[test]
fn captura_de_la_lista_de_escenas() {
    let mut stage = Stage::new();
    let mut app = example(&stage.ctx);
    app.overlay.pretend = Some(moment(false));
    let names = ["Empezamos pronto", "Solo charlando", "Ahora vuelvo", "Preguntas del chat", "Hasta la próxima"];
    app.config.scenes.extend(names.map(|name| Scene { name: name.into(), items: Vec::new() }));
    app.config.hotkeys.scenes = ["Ctrl+Shift+1", "Ctrl+Shift+2", "Ctrl+Shift+3"].map(|keys| Some(keys.to_owned())).into();
    let click = |stage: &mut Stage, app: &mut App, at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at), button(true)], vec![button(false)]] {
            stage.frame(PAGE, 1.0, events, |ui| app.main_screen(ui));
        }
    };
    let closed = big(&mut stage, &mut app, PAGE, "escenas-cerrada");
    assert!(!closed.iter().any(|(text, _)| text == names[4]), "cerrada muestra solo la que se ve");
    // La lista y la transición quedan alineadas (cada letra empieza a dibujarse un poco antes o
    // después), y entran en su tarjeta.
    let (scene, fade, sources) = (find(&closed, "Jugando"), find(&closed, "Fundido 250 ms"), find(&closed, "Fuentes"));
    assert!((scene.left() - fade.left()).abs() < 3.0, "{scene:?} {fade:?}");
    assert!(fade.bottom() + 20.0 < sources.top(), "{fade:?} {sources:?}");
    click(&mut stage, &mut app, scene.center());
    let open = big(&mut stage, &mut app, PAGE, "escenas-abierta");
    for name in names.into_iter().chain(["Charla", "Ctrl+Shift+3"]) {
        assert!(find(&open, name).bottom() < PAGE.y, "«{name}» fits");
    }
    click(&mut stage, &mut app, find(&open, names[4]).center());
    assert_eq!(app.config.active_scene, 6);
    let chosen = big(&mut stage, &mut app, PAGE, "escenas-elegida");
    assert!(chosen.iter().any(|(text, _)| text == names[4]) && !chosen.iter().any(|(text, _)| text == names[3]), "elegir la cierra: {chosen:?}");

    // Mover la que se ve no cambia de escena.
    app.move_scene(6, 5);
    assert_eq!((app.config.active_scene, app.config.scene().name.as_str(), app.config.scenes[6].name.as_str()), (5, names[4], names[3]));

    // El nombre se escribe en el lugar de la lista: Escape no lo cambia y Enter sí.
    let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
    for (end, wanted) in [(egui::Key::Escape, names[4]), (egui::Key::Enter, "Chau")] {
        app.scene_ui.renaming = Some((5, String::new()));
        for events in [Vec::new(), Vec::new(), vec![egui::Event::Text("Chau".into())], key(end), Vec::new()] {
            stage.frame(PAGE, 1.0, events, |ui| app.main_screen(ui));
        }
        assert!(app.scene_ui.renaming.is_none());
        assert_eq!(app.config.scene().name, wanted);
    }
    app.scene_ui.renaming = Some((5, "Chau".into()));
    big(&mut stage, &mut app, PAGE, "escenas-nombre");
    app.scene_ui.renaming = None;

    // Con todas las que entran, se abre mostrando la que se ve, aunque esté al final.
    while app.config.scenes.len() < crate::scene::MAX_SCENES {
        let name = format!("Escena {}", app.config.scenes.len() + 1);
        app.config.scenes.push(Scene { name, items: Vec::new() });
    }
    app.config.active_scene = crate::scene::MAX_SCENES - 1;
    let last = app.config.scene().name.clone();
    let closed = big(&mut stage, &mut app, PAGE, "escenas-todas-cerrada");
    click(&mut stage, &mut app, find(&closed, &last).center());
    let open = big(&mut stage, &mut app, PAGE, "escenas-todas");
    let mut shown: Vec<_> = open.iter().filter(|(text, _)| *text == last).map(|(_, rect)| *rect).collect();
    shown.sort_by(|a, b| a.top().total_cmp(&b.top()));
    assert!(shown.len() == 2 && shown[1].top() - shown[0].bottom() < 340.0, "la elegida está a la vista: {shown:?}");
}

#[test]
fn captura_de_los_ajustes() {
    let mut stage = Stage::new();
    let mut app = example(&stage.ctx);
    app.overlay.pretend = Some(moment(false));
    for (page, name) in SettingsPage::ALL.into_iter().zip(["general", "transmision", "grabacion", "audio", "video", "atajos"]) {
        for open in [false, true] {
            if open && matches!(page, SettingsPage::General | SettingsPage::Hotkeys) {
                continue;
            }
            stage.ctx.data_mut(|d| d.insert_temp(advanced_id(page), open));
            app.settings = Some(SettingsDialog { draft: app.config.clone(), page, capturing: None, shown_keys: [false; 2], source: Some((1920, 1080)) });
            let texts = big(&mut stage, &mut app, PAGE, &format!("ajustes-{name}{}", if open { "-avanzado" } else { "" }));
            find(&texts, "Ajustes");
        }
    }
    // Conectar el chat de Twitch, paso por paso, y en vivo.
    stage.ctx.data_mut(|d| d.insert_temp(advanced_id(SettingsPage::Stream), false));
    let mut twitch = |app: &mut App, name: &str, wanted: &[&str]| {
        app.settings = Some(SettingsDialog { draft: app.config.clone(), page: SettingsPage::Stream, capturing: None, shown_keys: [false; 2], source: None });
        let texts = big(&mut stage, app, PAGE, &format!("ajustes-twitch-{name}"));
        let mut right = 0.0;
        for text in wanted {
            let rect = find(&texts, text);
            assert!(rect.max.x < PAGE.x - 140.0 && rect.max.y < PAGE.y - 60.0, "«{text}» fits: {rect:?}");
            // Los del renglón van en este orden, sin taparse.
            assert!(rect.min.x > right, "«{text}» covers what is before it: {rect:?}");
            right = rect.max.x;
        }
        texts
    };
    twitch(&mut app, "conectar", &["Chat y alertas", "Conectar"]);
    app.twitch_state.sign_in = SignIn::Asking;
    twitch(&mut app, "pidiendo", &["Chat y alertas", "Conectando…"]);
    app.twitch_state.sign_in = SignIn::Waiting { code: "WWWWMMMM".into(), page: String::new() };
    let waiting = twitch(&mut app, "codigo", &["Chat y alertas", "WWWWMMMM", "Copiar", "Cancelar"]);
    find(&waiting, "Abrir la página de Twitch otra vez");
    app.twitch_state.sign_in = SignIn::Failed("Se venció el código. Pedí otro.".into());
    let failed = twitch(&mut app, "error", &["Chat y alertas", "Reintentar"]);
    find(&failed, "Se venció el código. Pedí otro.");
    (app.config.twitch.login, app.config.twitch.user_id, app.config.twitch.access_token) = ("lucho_mdz".into(), "1".into(), "a".into());
    twitch(&mut app, "conectado", &["Chat y alertas", "Conectado como lucho_mdz", "Desconectar"]);
    app.settings = None;
    app.audio_window = Some(ChannelId::Mic);
    big(&mut stage, &mut app, PAGE, "ventana-filtros");
    app.audio_window = None;
    app.scene_ui.properties = app.scene_ui.selected;
    big(&mut stage, &mut app, PAGE, "ventana-propiedades");
    app.scene_ui.properties = None;
    app.stream_ui.stats_open = true;
    big(&mut stage, &mut app, PAGE, "ventana-estadisticas");
}

/// La ventanita encima del juego, como en la maqueta, y tal como queda la ventana.
fn bar(stage: &mut Stage, state: &mut OverlayState, view: &BarView<'_>, name: &str) {
    let shape = state.shape(view);
    let [_, _, w, h] = shape.window;
    let size = vec2(w as f32, h as f32);
    for _ in 0..3 {
        stage.frame(size, 1.0, Vec::new(), |ui| {
            overlay_ui::draw_overlay(ui, state, view, &shape, 1.0);
        });
    }
    let output = stage.frame(size, 1.0, Vec::new(), |ui| {
        overlay_ui::draw_overlay(ui, state, view, &shape, 1.0);
    });
    let Some(dir) = folder() else { return };
    let mut picture = stage.picture(output, size, 1.0);
    // Lo que Windows recorta de la ventana.
    for (i, pixel) in picture.pixels.iter_mut().enumerate() {
        let at = pos2((i % w as usize) as f32 + 0.5, (i / w as usize) as f32 + 0.5);
        let inside = shape.parts().any(|part| {
            let near = part.shrink(shape.radius).clamp(at);
            part.contains(at) && at.distance(near) <= shape.radius
        });
        if !inside {
            *pixel = [0.0; 4];
        }
    }
    picture.save(&dir.join(format!("{name}.png")));
}

#[test]
fn captura_de_la_ventanita() {
    let mut stage = Stage::new();
    let say = |user: &str, text: &str| ChatMessage { user: user.into(), text: text.into(), color: None, bits: 0, platform: crate::twitch::ChatPlatform::Twitch };
    let messages = [
        say("lucho_mdz", "¡Cuidado con el grandote!"),
        say("tomi.gg", "Se escucha perfecto"),
        say("nacho_77", "Abrí el cofre de la izquierda"),
        say("meli_juega", "Jajaja, casi te agarra"),
        say("agus.dev", "Buenísimo cómo se ve"),
    ]
    .into();
    let nobody = std::collections::VecDeque::new();
    let names: Vec<String> = ["Jugando", "Charla"].map(String::from).into();
    let alert = AlertKind::Follow { user: "meli_juega".into() };
    let mut view = BarView {
        streaming: true,
        recording: true,
        paused: false,
        mic_muted: false,
        elapsed_secs: 754,
        recorded_secs: 754,
        ask_to_end: true,
        signs: Signs::default(),
        notice: None,
        figures: "60 fps · 0 perdidos · 121 GB".into(),
        scene_names: &names,
        active_scene: 0,
        chat_messages: &messages,
        chat_hint: "",
        chat_missing: false,
        current_alert: None,
    };
    let mut state = OverlayState::new([1.0, 0.0]);
    state.monitor = Some([0, 0, 1920, 1080]);
    bar(&mut stage, &mut state, &view, "ventanita-tirita");
    state.unread_chat = 3;
    bar(&mut stage, &mut state, &view, "ventanita-tirita-mensajes");
    view.signs = Signs { mic_muted: true, paused: true, load: true, network: true, low_disk: true };
    bar(&mut stage, &mut state, &view, "ventanita-tirita-senales");
    view.signs = Signs::default();
    state.unread_chat = 0;
    state.controls_open = true;
    bar(&mut stage, &mut state, &view, "ventanita-controles");
    state.chat_open = true;
    bar(&mut stage, &mut state, &view, "ventanita-todo");
    (state.scenes_open, view.mic_muted, view.paused) = (true, true, true);
    view.signs = Signs { mic_muted: true, paused: true, load: true, ..Signs::default() };
    view.notice = Some("Placa al límite: bajale los gráficos al juego".into());
    view.current_alert = Some(&alert);
    bar(&mut stage, &mut state, &view, "ventanita-escenas-y-aviso");
    // Sin cuenta conectada, el chat ofrece conectarla.
    (view.chat_messages, view.chat_hint, view.chat_missing, view.current_alert) = (&nobody, "El chat de Twitch no está conectado", true, None);
    (state.scenes_open, state.controls_open) = (false, false);
    bar(&mut stage, &mut state, &view, "ventanita-chat-sin-conectar");
    (view.chat_messages, view.chat_missing, state.controls_open) = (&messages, false, true);
    (state.scenes_open, state.chat_open, state.asking_to_end) = (false, false, true);
    bar(&mut stage, &mut state, &view, "ventanita-terminar");
    state.place = [0.0, 1.0];
    (state.asking_to_end, state.chat_open, view.streaming) = (false, true, false);
    bar(&mut stage, &mut state, &view, "ventanita-solo-grabar-abajo");
}

/// Lo que se quiere con la música: el juego por un lado, Spotify por el otro, sin el sistema, y
/// solo Spotify afuera del VOD.
fn game_and_music(ctx: &egui::Context) -> App {
    let mut app = connected(ctx);
    if let Some(LayerKind::Window(game)) = app.config.scenes[0].items.first_mut().map(|item| &mut item.kind) {
        game.label = "Veloren — veloren-voxygen.exe".into();
    }
    (app.config.system_audio, app.system) = (false, None);
    for (key, pid, live_only) in [(GAME_AUDIO, 6, false), ("Spotify.exe", 7, true)] {
        app.config.add_app_audio(key.into());
        app.config.app_audio_mut(key).unwrap().channel.live_only = live_only;
        app.app_inputs.push((key.into(), Input::idle(InputKind::Application(pid))));
    }
    app.mic.as_ref().unwrap().shared.set_device_name(Some("Micrófono (4-GM300)".into()));
    app.audio_apps = ["chrome.exe", "Discord.exe", "Spotify.exe", "veloren-voxygen.exe"].map(|exe| crate::capture::AudioApp { exe: exe.into(), title: exe.into() }).into();
    app
}

fn click(stage: &mut Stage, app: &mut App, at: egui::Pos2, times: usize) {
    for pressed in [true, false].into_iter().cycle().take(times * 2) {
        let events = vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }];
        // Seguidos, para que dos clics cuenten como doble.
        stage.time -= 0.45;
        stage.frame(PAGE, 1.0, events, |ui| app.main_screen(ui));
    }
}

#[test]
fn captura_del_audio() {
    let mut stage = Stage::new();
    let mut app = game_and_music(&stage.ctx);
    for (size, name) in [(PAGE, "audio"), (MIN_WINDOW, "audio-minima"), (vec2(1600.0, 900.0), "audio-ancha")] {
        let page = big(&mut stage, &mut app, size, name);
        let (mic, music, out, inside) = (find(&page, "Micrófono"), find(&page, "Spotify"), find(&page, "Sin VOD"), find(&page, "Con VOD"));
        assert!(mic.top() < music.top() && out.bottom() < size.y, "{name}: todo entra");
        assert!((out.center().x - inside.center().x).abs() < 2.0 && (out.center().y - music.center().y).abs() < 5.0, "{name}: los botones, parejos: {out:?} {inside:?}");
        // Ni el sistema, ni el nombre del micrófono, ni textos de más.
        for gone in ["Sistema", "GM300", "Agregar un programa", "Filtros"] {
            assert!(page.iter().all(|(text, _)| !text.contains(gone)), "{name}: «{gone}»");
        }
    }
    big_at(&mut stage, &mut app, PAGE, 1.5, "audio-nitida");
}

#[test]
fn captura_de_las_propiedades_del_audio() {
    let mut stage = Stage::new();
    let mut app = game_and_music(&stage.ctx);
    // Un clic lo elige y dos abren de dónde sale, en cada renglón.
    let page = big(&mut stage, &mut app, PAGE, "audio-otra-vez");
    for (row, says) in [("Spotify", "Programa"), ("Micrófono", "Dispositivo")] {
        let at = find(&page, row).center();
        click(&mut stage, &mut app, at, 1);
        assert_eq!(app.audio_window, None, "{row}: un clic solo lo elige");
        assert!(app.audio_selected.is_some());
        stage.time += 5.0;
        click(&mut stage, &mut app, at, 2);
        assert!(app.audio_window.is_some(), "{row}: dos clics lo abren");
        // La lista de verdad de esta PC no hace falta para la imagen.
        app.audio_apps = ["chrome.exe", "Discord.exe", "Spotify.exe", "veloren-voxygen.exe"].map(|exe| crate::capture::AudioApp { exe: exe.into(), title: exe.into() }).into();
        let window = big(&mut stage, &mut app, PAGE, &format!("audio-propiedades-{}", if row == "Spotify" { "spotify" } else { "microfono" }));
        find(&window, says);
        find(&window, &format!("Propiedades: {row}"));
        find(&window, "Filtros");
        app.audio_window = None;
        stage.time += 5.0;
    }
    app.audio_window = Some(ChannelId::App(GAME_AUDIO.into()));
    let game = big_at(&mut stage, &mut app, PAGE, 1.5, "audio-propiedades-juego");
    find(&game, "El juego capturado");
    find(&game, "Solo veloren-voxygen.exe");
}

#[test]
fn captura_de_otros_audios() {
    let mut stage = Stage::new();
    let mut app = game_and_music(&stage.ctx);
    // Con el sistema prendido y dos programas aparte, uno se oiría dos veces: se dice.
    app.config.system_audio = true;
    app.system = Some(Input::idle(InputKind::SystemExcept(7)));
    let doubled = big(&mut stage, &mut app, PAGE, "audio-con-sistema");
    find(&doubled, "Sistema");
    assert!(doubled.iter().any(|(text, _)| text.contains("Quitá «Sistema»")), "{doubled:?}");
    // Sin nada, la lista invita a agregar.
    (app.config.system_audio, app.config.mic) = (false, false);
    app.config.app_audios.clear();
    find(&big(&mut stage, &mut app, PAGE, "audio-vacio"), "Agregar un audio");
    // Sin Twitch no hay VOD.
    let mut app = game_and_music(&stage.ctx);
    app.config.stream.stream_to(Destination::Twitch, false);
    assert!(big(&mut stage, &mut app, PAGE, "audio-solo-youtube").iter().all(|(text, _)| !text.contains("VOD")));
}

/// El «+» ofrece primero el juego que se captura, y lo que se sacó.
#[test]
fn captura_del_menu_de_audio() {
    let mut stage = Stage::new();
    let mut app = game_and_music(&stage.ctx);
    app.config.app_audios.clear();
    app.app_inputs.clear();
    let page = big(&mut stage, &mut app, PAGE, "audio-antes-del-menu");
    let title = find(&page, "Audio");
    click(&mut stage, &mut app, pos2(title.right() + 26.0, title.center().y), 1);
    app.audio_apps = ["Spotify.exe", "chrome.exe"].map(|exe| crate::capture::AudioApp { exe: exe.into(), title: exe.into() }).into();
    let menu = big_at(&mut stage, &mut app, PAGE, 1.5, "audio-menu");
    let (game, system, spotify) = (find(&menu, "Juego · Veloren-voxygen"), find(&menu, "Sistema"), find(&menu, "Spotify"));
    assert!(game.top() < system.top() && system.top() < spotify.top() && game.top() > 0.0);
    click(&mut stage, &mut app, game.center(), 1);
    assert_eq!(app.config.app_audios.iter().map(|a| a.exe.as_str()).collect::<Vec<_>>(), [GAME_AUDIO]);
    assert_eq!(app.audio_selected, Some(ChannelId::App(GAME_AUDIO.into())));
}
