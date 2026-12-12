# statues-mc Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplicación de escritorio (Linux y Windows) que convierte la skin de un jugador en una estatua de bloques para survival y la exporta.

**Architecture:** Un crate binario con módulos puros (`skin` -> `model` -> `grid` -> `export`) y una capa `ui` encima. `BlockGrid` es lo único que consumen visor, materiales y exportadores, así la vista previa coincide bloque a bloque con el archivo.

**Tech Stack:** Rust 1.100, `eframe` 0.36, `rfd`, `ureq` 3, `image` (solo png), `fastnbt` 2, `flate2`, `serde`, `serde_json`, `base64`, `thiserror`; `zip` solo como dev-dependency. Versiones exactas: las que resuelva `cargo add`; `Cargo.lock` se commitea.

**Spec:** `docs/superpowers/specs/2026-12-12-statues-mc-design.md`

## Global Constraints

- Raíz del proyecto: `/mnt/General/Minecraft/MC-Tools/statues-mc`. Versiones de 1.12.2 a 26.4.
- No se distribuyen texturas ni skins de Mojang. Los fixtures de test son propios.
- Ningún pánico por datos externos (red, PNG, disco): todo error llega a la UI como texto en español. Textos de la UI en español; código en inglés.
- Cada tarea termina con `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` en verde.
- Coordenadas: x = este, y = arriba, z = sur. La estatua mira al sur (+Z); su brazo derecho queda en x bajas.
- Índice de celda en todos los módulos y formatos: `(y*size_z + z)*size_x + x`.
- Cada commit termina con:
  `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`
  `Claude-Session: https://claude.ai/code/session_01D3Qs5p9vZJF2nG3R3G9HZQ`

## Review Focus

1. Username vacío, inválido o inexistente, sin red o 429: mensaje claro, la UI sigue usable (Tarea 6).
2. PNG corrupto, 128x128, o capa base transparente: error o capa base opaca (Tarea 3).
3. Todos los bloques excluidos: aviso y exportar deshabilitado (Tareas 5 y 11).
4. Escala 8: altura > mundo y paletas > 127 entradas (Tareas 8, 9, 11).
5. Destino sin permisos o inexistente: error, sin destruir un archivo previo (Tarea 7).

---

### Task 1: Esqueleto y color

**Files:** Create `Cargo.toml`, `.gitignore`, `src/main.rs`, `src/color.rs`

**Produces:**
```rust
pub struct Adjust { pub brightness: f32 /*-1..1, neutro 0*/, pub contrast: f32 /*0..2, neutro 1*/, pub saturation: f32 /*0..2, neutro 1*/ }  // impl Default = neutro
pub fn adjust(rgb: [u8; 3], a: &Adjust) -> [u8; 3]
pub fn to_oklab(rgb: [u8; 3]) -> [f32; 3]
```

- [ ] `git init`, `cargo init --name statues-mc`, `cargo add` de las dependencias; release con `lto = "thin"`; `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
- [ ] Tests (fallan primero): `oklab_white_black` (blanco L≈1.0 ±0.001, negro L=0), `adjust_identity`, `saturation_zero_is_gray` (r==g==b)
- [ ] Implementar `color.rs` (OKLab de Björn Ottosson, sRGB -> lineal)
- [ ] Verificar y commit `feat: project skeleton and color math`

### Task 2: Tabla de bloques

**Files:** Create `src/blocks.rs`, `src/blocks_data.rs` (generado), `examples/extract_colors.rs`

**Produces:**
```rust
pub enum Family { Wool, Concrete, Terracotta, Planks, Stone, Other, Expensive }
pub struct Legacy { pub name: &'static str, pub props: &'static [(&'static str, &'static str)], pub id: u8, pub data: u8 }
pub struct BlockDef { pub id: &'static str, pub since: u32, pub legacy: Option<Legacy>, pub rgb: [u8; 3], pub family: Family }
pub struct McVersion { pub name: &'static str, pub data_version: u32, pub height: u32 }
pub const VERSIONS: &[McVersion];
pub fn palette(v: &McVersion, families: &[Family], excluded: &[&str]) -> Vec<&'static BlockDef>
pub fn nearest(lab: [f32; 3], pal: &[&'static BlockDef]) -> Option<&'static BlockDef>
pub fn filler() -> &'static BlockDef  // minecraft:cobblestone, ignora familias y exclusiones
```

`VERSIONS` (nombre, DataVersion, altura): 1.12.2 1343 256; 1.13.2 1631 256; 1.14.4 1976 256; 1.15.2 2230 256; 1.16.5 2586 256; 1.17.1 2730 256; 1.18.2 2975 384; 1.19.4 3337 384; 1.20.1 3465 384; 1.20.6 3839 384; 1.21.1 3955 384; 1.21.4 4189 384; 1.21.11 4671 384; 26.1.2 4790 384; 26.2 4903 384; 26.3 5023 384; 26.4 5136 384. Comprobar 3465 en minecraft.wiki/w/Data_version (el resto ya está verificado).

Lista de bloques (entrada del extractor, con nombre de textura):
- `since` 1343, con `Legacy` (nombre 1.12, props, id:data):
  - 16 lanas `wool` 35:0-15, 16 hormigones `concrete` 251:0-15, 16 terracotas `stained_hardened_clay` 159:0-15; prop `color` en orden: white, orange, magenta, light_blue, yellow, lime, pink, gray, **silver** (= light_gray), cyan, purple, blue, brown, green, red, black
  - `hardened_clay` 172 (terracotta); `planks` variant oak, spruce, birch, jungle, acacia, dark_oak 5:0-5
  - `stone` variant stone, granite, smooth_granite, diorite, smooth_diorite, andesite, smooth_andesite 1:0-6
  - `cobblestone` 4; `stonebrick` variant=stonebrick 98; `brick_block` 45; `sandstone` type=sandstone 24; `red_sandstone` type=red_sandstone 179; `netherrack` 87; `end_stone` 121; `nether_brick` 112; `red_nether_brick` 215; `purpur_block` 201; `prismarine` variant prismarine, prismarine_bricks, dark_prismarine 168:0-2
  - Other: `dirt` variant=dirt/coarse_dirt, snowy=false 3:0-1; `obsidian` 49; `snow` 80 (moderno `snow_block`); `clay` 82; `quartz_block` variant=default 155; `nether_wart_block` 214; `packed_ice` 174
  - Expensive: `gold_block` 41, `iron_block` 42, `diamond_block` 57, `emerald_block` 133, `lapis_block` 22
- Sin legacy: `smooth_stone` 1519; `crimson_planks`, `warped_planks`, `polished_blackstone`, `polished_blackstone_bricks` 2566; `netherite_block` (Expensive) 2566; `honeycomb_block` 2230; `cobbled_deepslate`, `polished_deepslate`, `deepslate_bricks`, `deepslate_tiles`, `tuff`, `calcite`, `dripstone_block`, `moss_block`, `amethyst_block` 2724; `waxed_copper_block`, `waxed_exposed_copper`, `waxed_weathered_copper`, `waxed_oxidized_copper` (Expensive) 2724; `mangrove_planks`, `mud_bricks`, `packed_mud` 3105; `cherry_planks`, `bamboo_planks` 3463; `pale_oak_planks` 4189

- [ ] Tests: `every_version_palette_nonempty`, `every_1_12_block_has_legacy` (`since <= 1343` <=> `legacy.is_some()`), `no_unwaxed_copper`, `version_filter` (1.12.2 sin `deepslate_tiles` ni `smooth_stone`), `exclusion_picks_next`, `nearest_empty_is_none`
- [ ] `examples/extract_colors.rs <dir-descargas>`: `piston-meta.mojang.com/mc/game/version_manifest_v2.json` -> JSON de 26.4 -> `downloads.client.url`; lee `assets/minecraft/textures/block/<textura>.png` con `zip`; media en RGB lineal del primer frame 16x16; aborta si hay píxeles transparentes o falta una textura; escribe `src/blocks_data.rs`. El directorio de descargas va fuera del repo.
- [ ] Ejecutarlo, revisar que `white_concrete` es casi blanco y `black_concrete` casi negro, verificar y commit `feat: survival block table`

### Task 3: Skin

**Files:** Create `src/skin.rs`, `tests/fixtures/` (generados por un helper de test)

**Produces:**
```rust
pub enum ArmModel { Classic, Slim }
pub struct Skin { pub img: image::RgbaImage /* siempre 64x64 */, pub arms: ArmModel }
pub fn decode_skin(png: &[u8], arms: ArmModel) -> Result<Skin, SkinError>
```

Normalización: alfa >= 128 es opaco; las regiones de la capa base se fuerzan opacas. En 64x32, brazo y pierna izquierdos = derechos reflejados (cara a cara, con las caras laterales intercambiadas) en (32,48) y (16,48); solo queda la capa de gorro.

- [ ] Tests con PNG creados en el test: `legacy_64x32_mirrors_limbs`, `rejects_wrong_size` (32x32, 128x128), `rejects_garbage`, `alpha_threshold` (127 transparente, 128 opaco), `base_layer_forced_opaque`
- [ ] Implementar; las HD 128x128 se rechazan con comentario `shortcut:`
- [ ] Verificar y commit `feat: skin decoding`

### Task 4: Modelo 3D

**Files:** Create `src/model.rs`

**Consumes:** `Skin`. **Produces:**
```rust
pub enum Overlay { Relief, Flat, Hidden }
pub enum Interior { Hollow, Solid }
pub struct Options { pub scale: u8 /*1..=8*/, pub overlay: Overlay, pub interior: Interior }
pub enum Cell { Air, Skin([u8; 3]), Fill }
pub struct Voxels { pub size: [u32; 3], pub cells: Vec<Cell> }
pub fn build(skin: &Skin, o: &Options) -> Voxels
```

UV estándar. Parte con origen (u,v) y tamaño (w,h,d): top (u+d,v), bottom (u+d+w,v), right (u,v+d), front (u+d,v+d), left (u+d+w,v+d), back (u+2d+w,v+d). Orígenes base / capa: cabeza (0,0)/(32,0) 8,8,8; torso (16,16)/(16,32) 8,12,4; brazo der. (40,16)/(40,32) 4|3,12,4; brazo izq. (32,48)/(48,48); pierna der. (0,16)/(0,32) 4,12,4; pierna izq. (16,48)/(0,48).

Orientación (columna 0 de cada cara): front x baja; back x alta; right z baja; left z alta; top x baja con fila 0 en z baja; bottom x baja con fila 0 en z alta (sin verificar, casi no se ve). Fila 0 de las caras verticales = arriba. En aristas gana: front, back, right, left, top, bottom.

Algoritmo: 1) rellenar cada parte escalada; 2) relieve: por cada píxel opaco de capa, `s×s` bloques de grosor 1 pegados por fuera de su cara, solo en celdas vacías (partes en el orden de la lista); 3) una celda con algún vecino (6) vacío conserva color; las demás son `Air` (hueco) o `Fill` (macizo), calculado sobre el conjunto; 4) recortar al mínimo volumen ocupado.

- [ ] Tests con skin de prueba (un color distinto por parte y cara): `dims_scale1` ([16,32,8]; finos [14,32,8]), `dims_scale_n` (1..=8 = n veces), `relief_adds_one_block` (ancho 16s+2), `relief_loses_to_base`, `hollow_has_no_enclosed_cells`, `solid_fills_interior`, `flat_overlay_replaces_color`, `faces_south` (color "front" de la cabeza en z máxima), `right_arm_low_x`
- [ ] Implementar, verificar y commit `feat: voxel statue model`

### Task 5: Cuantización y materiales

**Files:** Create `src/grid.rs`, `src/materials.rs`

**Produces:**
```rust
pub struct BlockGrid { pub size: [u32; 3], pub palette: Vec<&'static BlockDef> /* solo usados */, pub cells: Vec<u16> /* 0 = aire, k = palette[k-1] */ }
pub struct EmptyPalette;
pub fn quantize(v: &Voxels, adj: &Adjust, pal: &[&'static BlockDef]) -> Result<BlockGrid, EmptyPalette>
pub struct Line { pub block: &'static str, pub count: u32, pub stacks: u32, pub rest: u32 }
pub fn materials(g: &BlockGrid) -> Vec<Line>  // count descendente
```

`Fill` usa `filler()`. `adjust` se aplica antes de `nearest`.

- [ ] Tests: `quantize_empty_palette_errs`, `fill_uses_cobblestone`, `materials_stacks` (130 -> 2 stacks, resto 2), `materials_sum_equals_nonair`
- [ ] Implementar (cachear `nearest` por RGB), verificar y commit `feat: block quantization and materials`

### Task 6: Descarga de Mojang

**Files:** Create `src/mojang.rs`

**Produces:**
```rust
pub enum FetchError { InvalidName, NotFound, NoCustomSkin, RateLimited, Network(String), BadResponse(String) }  // Display en español
pub fn validate_username(s: &str) -> bool  // 1..=16 de [A-Za-z0-9_]
pub fn fetch_skin(username: &str) -> Result<Skin, FetchError>
```

`GET https://api.mojang.com/users/profiles/minecraft/{name}` -> `{id,name}` (204/404 = NotFound, 429 = RateLimited). `GET https://sessionserver.mojang.com/session/minecraft/profile/{id}` -> `properties[name=="textures"].value` base64 -> `textures.SKIN.{url, metadata.model}` ("slim"; ausente = Classic; sin SKIN = NoCustomSkin). Timeout 10 s; descarga de skin limitada a 1 MiB; la URL debe ser de `textures.minecraft.net` (se sube a https).

- [ ] Tests sin red sobre funciones de parseo/estado: `parse_profile_slim`, `parse_profile_classic`, `no_skin_is_no_custom_skin`, `bad_base64_is_bad_response`, `status_mapping` (204, 404, 429), `invalid_username_rejected` (`""`, 17 chars, `a b`, `../x`), `rejects_foreign_skin_host`
- [ ] Implementar; probar una vez a mano con un username real; verificar y commit `feat: mojang skin download`

### Task 7: Exportador base y `.nbt`

**Files:** Create `src/export/mod.rs`, `src/export/structure.rs`

**Produces:**
```rust
pub enum Format { Litematic, Sponge, McEdit, Structure }
pub fn formats_for(v: &McVersion) -> &'static [Format]  // 1.12.2: Litematic, McEdit, Structure; resto: Litematic, Sponge, Structure
pub fn export(g: &BlockGrid, v: &McVersion, f: Format, path: &Path) -> std::io::Result<Vec<PathBuf>>
// en cada formato: pub fn encode(g, v) -> io::Result<Vec<u8>>  (gzip); decode(&[u8]) solo en #[cfg(test)]
```

Todo archivo se escribe a un temporal junto al destino y se renombra. Nombres por versión: 1.12.2 usa `legacy.name` + `legacy.props`; el resto, `id`.

Structure: `DataVersion`, `size` [3 int], `palette` [{Name, Properties}], `blocks` [{pos, state}] (sin aire), `entities` []. Límite por eje: 32 si DataVersion < 2566, si no 48. Si excede: `<nombre>_1.nbt…` (trozos vacíos se omiten) y `<nombre>_posiciones.txt` con el offset de cada uno.

- [ ] Tests: `formats_per_version`, `roundtrip_structure_modern`, `roundtrip_structure_1_12`, `split_over_limit` (33³ lleno: 8 `.nbt` + txt en 1.12.2; 48³ en 26.4: 1 archivo), `export_to_missing_dir_errs`, `failed_export_keeps_old_file`
- [ ] Implementar, verificar y commit `feat: structure nbt export`

### Task 8: `.schem` y `.schematic`

**Files:** Create `src/export/sponge.rs`, `src/export/mcedit.rs`

Sponge v2, raíz con nombre `Schematic`: `Version`=2, `DataVersion`, `Width`/`Height`/`Length` short, `PaletteMax`, `Palette` {nombre: int, incluye `minecraft:air`}, `BlockData` byte array de varints.
MCEdit, raíz `Schematic`: `Width`/`Height`/`Length` short, `Materials`="Alpha", `Blocks` y `Data` byte arrays, `Entities` [], `TileEntities` [].

- [ ] Tests: `roundtrip_sponge`, `varint_over_127` (índice 200 = 2 bytes), `roundtrip_mcedit`, `mcedit_white_and_silver_wool` (35:0 y 35:8)
- [ ] Implementar, verificar y commit `feat: sponge and mcedit export`

### Task 9: `.litematic`

**Files:** Create `src/export/litematic.rs`

Raíz: `Version` (4 en 1.12.2, 5 en el resto: los cargadores aceptan versiones <= la suya), `MinecraftDataVersion`, `Metadata` {Name, Author, Description, TimeCreated y TimeModified long, RegionCount 1, TotalVolume, TotalBlocks, EnclosingSize {x,y,z}}, `Regions` {estatua: {`Position` {x,y,z}=0, `Size` {x,y,z}, `BlockStatePalette` [{Name, Properties}] con aire en el índice 0, `BlockStates` long array, `TileEntities`, `Entities`, `PendingBlockTicks` []}}.

Empaquetado: `bits = max(2, bits necesarios para palette.len()-1)`, entradas contiguas desde el bit menos significativo, **pueden cruzar dos longs**; longitud `ceil(volumen*bits/64)`.

- [ ] Antes de codificar: confirmar el cruce de longs en `LitematicaBitArray.java` de la rama `liteloader_1.12.2` de maruohon/litematica (lo demás ya se leyó en `SchematicBase`/`LitematicaSchematic`)
- [ ] Tests: `roundtrip_litematic_modern`, `roundtrip_litematic_1_12`, `version_field` (4 / 5), `bits_min_2`, `entry_spans_two_longs` (5 bits, índice 12), `long_array_len`
- [ ] Implementar, verificar y commit `feat: litematic export`

### Task 10: Visor 3D

**Files:** Create `src/ui/mod.rs`, `src/ui/viewer.rs`

**Produces:**
```rust
pub struct Face { pub center: [f32; 3], pub dir: u8 /*0..6: +x,-x,+y,-y,+z,-z*/, pub rgb: [u8; 3] }
pub fn visible_faces(g: &BlockGrid) -> Vec<Face>
pub struct Camera { pub yaw: f32, pub pitch: f32, pub zoom: f32 }
pub fn show(ui: &mut eframe::egui::Ui, faces: &[Face], cam: &mut Camera)
```

Proyección ortográfica en CPU, descarta caras traseras, ordena por profundidad y pinta un único `egui::Mesh`; sombreado fijo por dirección. Arrastrar gira, rueda hace zoom; vista inicial desde el sur. Comentario `shortcut:` (pasar a GPU si a escala 8 va lento).

- [ ] Tests: `single_block_6_faces`, `two_adjacent_10_faces`
- [ ] Implementar, verificar y commit `feat: 3d preview`

### Task 11: Aplicación

**Files:** Modify `src/ui/mod.rs`, `src/main.rs`; Create `src/ui/state.rs`

**Produces:** `State { skin, version, options, adjust, families, excluded }` y `pub fn generate(s: &State) -> Option<Result<BlockGrid, EmptyPalette>>` (sin egui, testeable).

Pantalla según el spec: barra de usuario; panel izquierdo (versión, escala con altura resultante, 2ª capa, interior, brillo/contraste/saturación y botón restablecer, familias con `Expensive` apagada, excluir bloques, exportar); centro visor; abajo materiales (total, stacks + resto, total general) con botón copiar. Descarga en `std::thread` + `mpsc`, botón deshabilitado mientras carga; un error no borra la estatua anterior. Exportar con diálogo `rfd` y menú filtrado por `formats_for`; muestra las rutas escritas o el error. Aviso si `size[1] > version.height`. Paleta vacía: aviso y exportar deshabilitado. Se regenera solo al cambiar algo.

- [ ] Tests: `defaults` (26.4, escala 1, Relief, Hollow, sin Expensive), `no_skin_no_grid`, `all_families_off_is_empty_palette`, `changing_version_filters_blocks`
- [ ] Implementar; arrancar la app, cargar un jugador real y exportar los cuatro formatos; verificar y commit `feat: desktop application`

### Task 12: Entrega

**Files:** Create `README.md`, `.github/workflows/build.yml`

- [ ] README en español: qué hace, compilar, usar, cómo abrir cada formato (Litematica, WorldEdit, bloque de estructura), limitaciones
- [ ] Workflow: matriz `ubuntu-latest` y `windows-latest`; fmt, clippy, test, `cargo build --release`, subir el binario como artefacto
- [ ] `cargo build --release` en Linux; commit `docs: readme and ci`
- [ ] Manual (usuario): abrir los archivos en 1.12.2 y 26.x; probar el `.exe`
