# statues-mc v3: plan

Spec: `docs/superpowers/specs/2026-12-12-statues-mc-v3-design.md`. Cada tarea: TDD, fmt + clippy -D warnings + test en verde, un commit.

## Reglas comunes
- `grid::geometry_key` da la cadena actual exacta con pose "De pie" y sin herramientas; solo se añade sufijo si algo no es el valor por defecto. Primer test de cada tarea: cadena literal del formato actual para `Options::default()`.
- `model::Options`: `Eq + Copy`, `#[serde(default)]`; campos nuevos enteros/enums (ángulos `i16`). settings.json antiguo debe cargar igual.
- Lo que solo cambia bloques (estilo de color, "usar bloques reales") va fuera de `Options` y de la clave.
- Sin unwrap/expect nuevos fuera de tests. UI en español.

## Tarea 1: color
- Extractor: añadir `spread: f32` a `BlockDef` = media de la distancia OKLab de cada píxel al color medio (16×16, primer cuadro), 3 decimales; regenerar `blocks_data.rs` ejecutándolo (red necesaria; descargas fuera del repo; no inventar valores).
- `ColorStyle { #[default] Fiel, Liso, Tramado }` como campo `style` de `Adjust`.
- `nearest(lab, pal, style)`: t objetivo, b bloque (OKLab); `C=hypot(a,b)`, `dL=Lt-Lb`, `dC=Ct-Cb`, `dH²=max(0,(at-ab)²+(bt-bb)²-dC²)`; `d²=dL²+(1.5·dC)²+(2.0·dH)²+gris+ruido`; `gris = Ct<0.03 ? (2.0·Cb)² : 0`; `ruido=(k·spread)²`, k=0.6 (Fiel, Tramado), 2.0 (Liso).
- Tramado en `quantize`: mejor A y segundo B; `f=clamp(dot(t-A,B-A)/|B-A|²,0,1)`; usar B si `f > umbral(x,y,z)` (celda de la rejilla recortada, índice `(y*sz+z)*sx+x`). Bayer 4×4×4: `v = Σ_{b=0..1} (((x>>b)&1)<<2 | (((y^x)>>b)&1)<<1 | ((z^y)>>b)&1) << (3·(1-b))`, `umbral=(v+0.5)/64`. Fill sigue cobblestone.
- UI: selector "Fiel / Liso / Tramado" junto a brillo/contraste/saturación.
- Tests (paleta completa última versión): grises 128, 60, 200 → croma de bloque <0.04; negro → black_concrete o black_wool; blanco → L>0.9 y C<0.04; piel [198,134,66] y [240,190,160] → |Δtono|<35°, C>0.03, no lana magenta/rosa; rojo, azul, lima saturados → su familia de color; Liso nunca elige más spread que Fiel en una muestra; Bayer es permutación de 0..64; Tramado determinista.

## Tarea 2: poses
- `Pose { head, right_arm, left_arm, right_leg, left_leg: [i16;3] /* pitch, yaw, roll en grados */ }` en `Options` (default 0). El torso no rota. `Preset {DePie,Caminando,Saludando,Atacando,Minando,Sentado,BrazosArriba}` + `pose()`; solo UI.
- pitch>0 = extremidad hacia delante (+Z) / cabeza mira abajo; roll>0 = se separa del cuerpo; yaw>0 = gira a la izquierda de la estatua. `R = Ry(yaw)·Rx(pitch)·Rz(roll)`. Fijar signos con test (brazo derecho pitch 90: la punta queda en la z máxima).
- Presets (lo no listado es 0): Caminando RA[-30,0,0] LA[30,0,0] RL[30,0,0] LL[-30,0,0]; Saludando RA[0,0,150] head[0,-10,0]; Atacando RA[100,0,0] LA[-20,0,0] RL[15,0,0] LL[-15,0,0]; Minando RA[60,0,0] head[20,0,0] LA[-10,0,0]; Sentado RL[90,0,5] LL[90,0,5] RA[30,0,0] LA[30,0,0]; BrazosArriba RA[0,0,170] LA[0,0,170].
- Pivotes (píxeles sin escalar, coords de `part_min`): cabeza (8,24,4); brazo der (4-arm/2,22,4); brazo izq (12+arm/2,22,4); pierna der (6,12,4); pierna izq (10,12,4).
- Voxelizar por mapeo inverso (nunca rotar celdas hacia delante): AABB de la caja rotada (+1 de relieve); por cada centro p: `q = Rᵀ(p+0.5-pivot)+pivot`, `local=floor(q-min)`. En [0,dim) es base (color con `face_pixel`); en [-1,dim+1) fuera de la base es relieve (cara del eje que sobresale en orden `PRIORITY`, texel con coordenada sujeta a [0,dim), solo si el overlay es opaco). Dos pasadas (bases, luego relieve) en orden `Part::ALL`; rejilla = unión de AABBs + margen 1, luego recorte y `exposed`. f64; con ángulos 0 el resultado es idéntico bit a bit al actual (los tests actuales de model.rs no se tocan).
- Test obligatorio: una sola pieza unida por caras para cada preset × escala {1,2,3} × {Relief,Hidden} × {Classic,Slim}; si falla, rellenar con el color base las celdas a distancia ≤ s del pivote.
- Clave: pose no default → `-p` + 15 ángulos separados por `.`.
- UI: combo de presets, deslizadores (pitch y roll -180..180; yaw solo cabeza -90..90), "Restablecer". Regenerar al soltar el deslizador, como los demás.

## Tarea 3: herramientas
- `ToolKind {#[default] Ninguna,Pico,Espada}`, `Metal {Diamante,Netherita}`, `Hand{kind,metal}`, `Tools{right,left}` en `Options`. "Usar bloques reales" es un bool en settings/State.
- `Cell::Tool{rgb, blade: bool, metal}`. `quantize`: hoja + bloques reales + `diamond_block`/`netherite_block` disponible en la versión → ese bloque aunque no esté en la paleta; si no, `nearest` en la paleta, estilo Fiel, sin tramar.
- textures.rs: guardar también `assets/minecraft/textures/item/{diamond,netherite}_{pickaxe,sword}.png` y `stick.png` como `item_<n>.png`, con lector 16×16 que admite alfa; no se exigen para dar por válida una caché; `load_items(dir)`. Una caché sin iconos debe poder completarlos. Mango = píxel opaco donde stick.png también lo es; el resto, hoja. Sin iconos: `src/items.rs` con dos dibujos ASCII 16×16 propios (mango, hoja, borde) y colores por metal.
- `build(skin, o, items: &Items)`; `Items` por kind×metal de `Sprite` 16×16 `Option<([u8;3], blade)>`.
- Colocación (antes de rotar el brazo, brazo colgando): agarre G = (centro x del brazo, 1, 2) px; sprite en plano X = centro del brazo, grosor 1 px; u → +Z, v → -Y; el píxel (2,13) del sprite cae en G; giro del sprite -35° alrededor de X por G; 1 px = s bloques; misma voxelización inversa; mano izquierda igual sin espejar. Las celdas de herramienta van después de la estatua con `get_or_insert`.
- Clave: con herramientas `-t<der><izq>` (p. ej. `-tPD0`) más `i` (icono) o `d` (dibujo propio).
- UI: por mano tipo y metal, casilla "Usar bloques reales"; netherita real no disponible antes de DataVersion 2566.
- Tests: ambas manos × cada preset × s∈{1,2} una sola pieza; netherita + reales en 1.12 sin ids netherite; diamante + reales pone diamond_block; sin herramientas clave antigua; dibujo propio tiene mango y hoja.
- README: color, poses, herramientas.
