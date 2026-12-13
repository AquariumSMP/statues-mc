# statues-mc v2: plan

Spec: `docs/superpowers/specs/2026-12-12-statues-mc-v2-design.md`. Cada tarea: TDD, `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` en verde, un commit. Comprobar las APIs de egui 0.38 en ~/.cargo/registry.

Datos: `DATA = eframe::storage_dir("statues-mc")` (requiere feature `persistence`; no implementar `App::save`). Si es `None`, funcionar sin caché ni persistencia, con aviso. `DATA/textures/<nombre>.png` + `DATA/textures/version.txt` (marca de caché completa); `DATA/settings.json`, `palettes.json`, `progress.json`.

## Tarea 1: texturas reales
- `zip` pasa a dependencies (`default-features=false, features=["deflate"]`).
- Nuevo `src/textures.rs`: `enum Side{Top,Side,Bottom}`, `texture_name(id,side)->String`, `all_names()`, `cache_dir()`, `load_cached(dir)->Option<HashMap<String,RgbaImage>>`, `download(dir)->Result<(),TextureError>` (mensajes en español), `tile(png)->Option<RgbaImage>` (ancho 16, alto múltiplo de 16, primer cuadro, todo alfa 255), `build_atlas(tiles)->Atlas{image: egui::ColorImage, uv: HashMap<String,egui::Rect>}`.
- Jar: `textures/block/<nombre>.png` en `assets/minecraft/`. Distintas por cara: sandstone (sandstone_top / sandstone / sandstone_bottom), red_sandstone (igual patrón), quartz_block (quartz_block_top / _side / _bottom); revisar en examples/extract_colors.rs y en el jar si algún bloque añadido (basalto, deepslate, tuff, blackstone) necesita otra. Renombres: snow_block→snow, waxed_copper_block→copper_block, waxed_X_copper→X_copper. Resto: id sin `minecraft:`.
- Descarga: `piston-meta.mojang.com/mc/game/version_manifest_v2.json` → `latest.release` → url → `downloads.client.url`. Mismo estilo de agente que mojang.rs: https_only, sin redirecciones, timeout 60 s, solo hosts exactos piston-meta/piston-data.mojang.com; límites 1 MiB JSON, 256 MiB jar, 1 MiB por entrada. Una textura que falte deja ese bloque en color plano.
- Atlas: teselas de 18×18 (16×16 + borde replicado 1 px), 16 columnas, entrada `"__white"`; `TextureOptions::NEAREST`.
- Visor: `Face` gana `cell:[u32;3]` y `block:&'static str`; `show(ui,faces,cam,tex: Option<(TextureId,&HashMap<String,Rect>)>)`; una sola malla texturizada, color de vértice = sombreado; si el bloque mide < 4 px en pantalla, color plano (no hay mipmaps). La clave de caché incluye el uso de textura.
- UV sin espejo (u, v hacia abajo en la textura): +z: u=+x v=-y; -z: u=-x v=-y; +x: u=-z v=-y; -x: u=+z v=-y; +y: u=+x v=+z; -y: u=+x v=-z. Sustituir el bucle cíclico de esquinas por tabla explícita.
- UI: cargar caché al arrancar; si falta, descargar en un hilo; estado "Texturas: descargando…" / "colores planos (sin conexión)" con botón Reintentar; casilla "Texturas".
- Tests: nombres (caras, snow, waxed), tile (16×32 ok; 15×16 y transparente no), atlas (UV sin solape, dentro de [0,1], borde replicado), orientación UV en +z y +y, host ajeno rechazado, `#[ignore]` de descarga real que compruebe todos los `all_names()` (ejecutarlo una vez).

## Tarea 2: paletas con nombre y persistencia
- `blocks::palette(v, allowed:&[&str])`; nuevas `available(v)`, `find(id)`. `State` pierde `families`/`excluded`, gana `allowed: Vec<&'static str>` (defecto: todo lo no Expensive). Actualizar todos los llamantes y tests.
- Nuevo `src/config.rs`: `dir()`, `load<T>(name)->Loaded<T>{Missing,Ok(T),Corrupt(String)}` (con `load_from(path)` para tests), `save<T>(name,&T)` atómico. Corrupto: aviso y no guardar sobre ese archivo.
- settings.json: version, options{scale,overlay,interior}, adjust, last_user, palette, textures. Versión desconocida → la última. palettes.json: `[{"name","blocks":[ids]}]`; importar/exportar un solo objeto `{"name","blocks"}` con rfd; ids desconocidos se descartan con aviso "N bloques desconocidos ignorados".
- UI: modos `Vista | Paletas | Construir` (Construir deshabilitado hasta tarea 4). Paletas: combo de paleta activa; Guardar como, Duplicar, Borrar (nunca la última), Importar, Exportar; buscador; por familia cabecera con "Todo"/"Nada"; rejilla de botones con icono 32 px (atlas; sin atlas, cuadro de color) y nombre, seleccionados = en la paleta; "Solo estos" (los visibles tras el filtro); bloques de versiones posteriores deshabilitados; botón "Solo piedra" y demás vía "solo esta familia". En el panel izquierdo, quitar familias y "Excluir bloques" y poner el combo de paleta.
- Iconos también en la lista de materiales.
- Tests: palette por versión e ids, ida y vuelta JSON, ids desconocidos contados, corrupto no se pisa, allowed vacío → EmptyPalette.

## Tarea 3: reemplazos, pintura y picking
- grid.rs: `struct Edits{replace: Vec<(&'static str,&'static str)>, paint: Vec<([u32;3],&'static str)>}`, `apply(grid,&Edits)->BlockGrid`: reemplazos en orden, luego pintura; paleta compactada sin duplicados; pintar aire no hace nada. `generate` = quantize + apply: un único BlockGrid para visor, materiales y export.
- Versión nueva: descartar ediciones con destino no disponible (aviso con número). Cambio de skin/escala/capa/interior: vaciar `paint` con aviso "Se descartaron N bloques pintados". Deshacer (máx. 100) con botón y Ctrl+Z.
- Visor: `show(..)->Option<Pick{cell,block,secondary}>`; picking por CPU recorriendo el orden de dibujo al revés con la misma transformación que la teselación (función compartida); contorno de la cara bajo el ratón; arrastrar sigue girando.
- UI: herramienta Girar / Pincel con bloque de pincel (selector con iconos de `available`); clic pinta; clic derecho "Cambiar <bloque> por…"; en materiales "Cambiar por…"; lista "Reemplazos (N)" con Quitar; "Borrar pintura". Los reemplazos se guardan en settings.json.
- Tests: reemplazo fusiona y materiales cuadran; pintura gana; aire intacto; cambio de versión; cambio de escala; deshacer; picking de un cubo (centro de rect → +z o +y, fuera → None).

## Tarea 4: guía por capas
- Nuevo `src/ui/build.rs`. `visible_faces(g, max_y: Option<u32>)`; `materials_layer(g,y)`; `grid_key(g)->String` (FNV-1a 64 sobre size, cells e ids de paleta). progress.json: `{"<grid_key>":[capas hechas]}`.
- UI Construir: slider y ◀ ▶ "Capa n / total" (también flechas del teclado); plano 2D en una sola malla (x derecha, z abajo, "N" arriba), icono de la cara superior (u=+x, v=+z), capa anterior atenuada, rejilla marcada cada 8, coordenadas relativas a la esquina mínima de exportación (verificar en export/*.rs) al pasar el ratón con el nombre del bloque, zoom con rueda y desplazamiento arrastrando; panel derecho con "Hecha", progreso total y materiales de la capa; en Vista, casilla "Mostrar solo hasta la capa actual".
- README: texturas, paletas, reemplazos, pintura, guía por capas, dónde se guardan los datos.
- Tests: max_y corta y crea tapa; suma de capas = total; grid_key estable/distinto; progreso ida y vuelta; el test de ventana dibuja Paletas y Construir.
