<p align="center"><img src="assets/logo.png" alt="Logo de statues-mc" width="160"></p>

# statues-mc

Aplicación de escritorio para Linux y Windows. Escribes el nombre de un jugador de Minecraft (Java Edition) y genera una estatua de su skin, incluida la segunda capa, con bloques que se consiguen en survival. La ves en 3D, consultas los materiales y la exportas para construirla.

Solo sirve para Java Edition. Necesita conexión a internet la primera vez, para descargar la skin desde Mojang.

## Conseguir el programa

**Windows.** El `.exe` sale del artefacto `statues-mc-Windows` de la pestaña Actions del repositorio en GitHub (hace falta haber iniciado sesión). También puedes compilarlo en Windows: instala Rust con [rustup](https://rustup.rs) (incluye o te pide las herramientas de compilación de C++ de Visual Studio) y sigue "Compilar".

**Linux.** Descarga el artefacto `statues-mc-Linux` y dale permiso de ejecución (`chmod +x statues-mc`), o compílalo. El binario del CI puede no arrancar en distribuciones con una glibc más antigua que la del servidor de compilación; en ese caso compílalo en tu equipo.

Los artefactos de Actions caducan a los 90 días; pasado ese plazo hay que volver a lanzar el workflow o compilar.

### Compilar

Requisitos:

- Rust 1.96 o posterior.
- Un compilador de C (`gcc` o `clang` en Linux). No hacen falta paquetes `-dev` de gráficos ni de fuentes.

```sh
cargo build --release --locked
```

El programa queda en `target/release/statues-mc` (`statues-mc.exe` en Windows).

### Diálogo de guardar en Linux

El diálogo de exportar necesita un portal de escritorio XDG (`xdg-desktop-portal` más el de tu entorno: GTK, GNOME, KDE...) o `zenity`. Si no hay ninguno, al exportar no aparece nada, como si hubieras cancelado. Instala uno de los dos.

## Usar

1. Escribe el nombre en **Usuario** y pulsa **Cargar**.
2. Ajusta:
   - **Versión**: 1.12.2, 1.13.2, 1.14.4, 1.15.2, 1.16.5, 1.17.1, 1.18.2, 1.19.4, 1.20.1, 1.20.6, 1.21.1, 1.21.4, 1.21.11, 26.1.2, 26.2, 26.3 o 26.4.
   - **Escala**: bloques por píxel, de 1 a 8. A escala 1 mide 32 de alto (hasta 34 con relieve). El programa avisa si supera la altura del mundo.
   - **2ª capa**: relieve (sobresale un bloque), plana (pintada encima) u oculta.
   - **Interior**: hueco o macizo (relleno de roca, `cobblestone`).
   - **Pose**: De pie, Caminando, Saludando, Atacando, Minando, Sentado o Brazos arriba. En **Ángulos** se ajustan a mano la cabeza, los brazos y las piernas (el torso no se mueve); **Restablecer pose** vuelve a De pie. Si una pose deja un trozo suelto, se une al resto con los bloques mínimos, para que todo se pueda construir pegado. Cada pose es una estatua distinta: su pintura y progreso se guardan aparte, y los de la estatua de pie no cambian.
   - **Mano derecha / Mano izquierda**: nada, pico o espada, de diamante o netherita, hecho con bloques. La forma es la del icono del objeto en el juego si ya se descargaron las texturas (aunque luego desactives **Texturas**); si no, un dibujo propio parecido. Los bloques salen de la paleta activa; con **Usar bloques reales** la hoja se hace con bloque de diamante o de netherita aunque no estén en la paleta (el de netherita existe desde 1.16). Como la forma del icono y la del dibujo no coinciden, la pintura y el progreso de una estatua con herramientas se guardan aparte para cada una: descarga las texturas antes de empezar a construirla.
   - **Brillo, contraste, saturación**: cambian la skin antes de elegir los bloques.
   - **Estilo de color**: **Fiel** (el color más parecido, dando más peso al tono que a la claridad), **Liso** (prefiere texturas uniformes) o **Tramado** (mezcla dos bloques en un patrón fijo para acercarse más al color) o **Clásico** (la comparación de colores de las primeras versiones, para seguir una estatua que ya estabas construyendo con ella). Cambiarlo, igual que los ajustes anteriores, cambia los bloques pero no la forma: la pintura y el progreso se conservan. Si tienes una estatua a medio construir con una versión anterior del programa, elige **Clásico** para recuperar los mismos bloques.
   - **Paleta**: qué bloques puede usar. En **Paletas** se eligen uno a uno o por familia; para usar solo piedra, pulsa "solo" en "Piedra y variantes". La familia "Caros" viene desactivada.
3. En la vista 3D, arrastra para girar y usa la rueda para acercar.
4. Debajo está la lista de materiales, con el total y los stacks. **Copiar** la pone en el portapapeles.
5. **Exportar…** y elige el formato.

Lo que ves (vista 3D, materiales, capas y archivo exportado) es siempre la misma estatua.

## Texturas

La primera vez que están activadas, el programa descarga el `client.jar` de la última versión desde los servidores de Mojang y guarda solo las texturas de los bloques que usa y los iconos del pico, la espada y el palo. No se distribuye ninguna textura con el programa. Sin conexión se ven colores planos y el botón **Reintentar** vuelve a probar. La casilla **Texturas** las desactiva (y entonces no se descarga nada). Si una versión nueva del programa necesita texturas que no pidió antes, vuelve a descargarlas.

## Paletas

Una paleta es la lista de bloques que puede usar la estatua. Para crear una, abre **Paletas**, pulsa **+ Nueva paleta**, escribe el nombre y pulsa Enter o **Crear**. Nace vacía: haz clic en los bloques para añadirlos.

- Cada bloque es un cuadro con su textura (el nombre sale al pasar el ratón). Los elegidos tienen borde y marca; los demás salen atenuados.
- **En tu paleta** muestra arriba los elegidos; un clic los quita.
- Cada familia tiene su contador y los botones "todo", "nada" y "solo" (deja la paleta solo con esa familia). **Marcar todo** y **Vaciar** actúan sobre la paleta entera, y con el buscador, **Solo estos** deja lo que se ve.
- **Renombrar**, **Duplicar**, **Borrar** (pide confirmación; siempre queda al menos una paleta), **Importar** y **Exportar paleta** (JSON).
- Los cambios se guardan automáticamente. Los bloques que no existen en la versión elegida salen desactivados.

## Reemplazar y pintar

- **Reemplazar** cambia un bloque por otro en toda la estatua: botón "Cambiar por…" en los materiales, o clic derecho sobre un bloque en la vista 3D. Los reemplazos activos aparecen en el panel izquierdo, con "Quitar".
- **Pintar**: elige la herramienta **Pincel** y un bloque, y haz clic en la vista 3D. Arrastrar sigue girando. **Deshacer** (o Ctrl+Z) revierte los últimos cambios y **Borrar pintura** quita todos los bloques pintados.

La pintura va unida a la forma de la estatua (usuario, skin, escala, 2ª capa, interior, pose y herramientas): al cambiar de forma se guarda aparte y vuelve cuando recuperas la anterior. Los reemplazos valen para todas. Al pasar a una versión en la que un bloque no existe, los cambios que lo usan se conservan pero no se aplican (con aviso).

## Construir por capas

En **Construir** se ve una capa cada vez, de abajo arriba, vista desde arriba con el norte hacia arriba (la estatua mira al sur). La capa de debajo aparece pequeña y tenue. Las líneas gruesas marcan cada 8 bloques. Al pasar el ratón salen las coordenadas `x y z` contando desde la esquina de abajo, oeste y norte de la estatua (la misma que usan los archivos exportados) y el nombre del bloque.

A la derecha están los materiales de la capa y la casilla **Hecha**. En la vista 3D, "Mostrar solo hasta la capa actual" enseña cómo debe quedar lo construido hasta ahí. Se cambia de capa con los botones "Abajo" y "Arriba", el control deslizante o las flechas del teclado.

El progreso (capas hechas y capa actual) va unido a la forma de la estatua, igual que la pintura: cambiar bloques, paleta o versión no lo borra. Cada skin descargada se guarda: al pulsar **Cargar** o abrir el programa (que vuelve a cargar el último usuario) se usa la guardada, sin conexión, aunque el jugador la haya cambiado. **Actualizar skin** descarga la actual y sustituye la guardada (si falla, se conserva). Con una skin nueva la estatua es otra: el trabajo anterior sigue guardado, pero el programa no conserva la skin antigua, así que exporta antes si quieres conservar la estatua.

## Dónde se guardan los datos

| Sistema | Carpeta |
|---|---|
| Linux | `~/.local/share/statues-mc/` |
| Windows | `%APPDATA%\statues-mc\data\` |

Contiene `settings.json` (ajustes, último usuario y reemplazos), `palettes.json`, `progress.json` (pintura y progreso de cada estatua), `skins/` (skins descargadas) y `textures/`. Si uno de esos `.json` de la carpeta está dañado, el programa avisa y no lo sobrescribe; una skin guardada dañada se vuelve a descargar. `progress.json` no pasa de 1 MiB: si se llena, se olvidan las estatuas que llevan más tiempo sin cambios (con aviso).

La estatua mira al sur.

## Abrir los archivos en el juego

| Formato | Versiones | Para |
|---|---|---|
| `.litematic` | todas | Litematica |
| `.schem` | 1.13 en adelante | WorldEdit |
| `.schematic` | 1.12.2 | WorldEdit |
| `.nbt` | todas | bloques de estructura |

### Litematica

Copia el `.litematic` a la carpeta `schematics/` de tu instalación de Minecraft. En el juego, abre el menú de Litematica (tecla M por defecto), carga el archivo y coloca la proyección.

### WorldEdit

Copia el `.schem` o `.schematic` a:

- Mod (Fabric, Forge, NeoForge): `config/worldedit/schematics/`
- Plugin (Bukkit, Spigot, Paper): `plugins/WorldEdit/schematics/`

Después:

```
//schem load nombre
//paste -a
```

`-a` no pega el aire, así no borra lo que ya haya alrededor.

### Bloque de estructura

Hace falta estar en modo creativo y ser operador con nivel de permisos 2 o más (en un solo jugador, con los trucos activados). Un operador en modo survival no puede abrir el bloque. Copia el `.nbt` a esta carpeta del mundo (créala si no existe):

| Versión | Carpeta |
|---|---|
| 1.12.2 | `<mundo>/structures/` |
| 1.13 a 1.21.11 | `<mundo>/generated/minecraft/structures/` |
| 26.x | `<mundo>/generated/minecraft/structure/` (en singular) |

Consigue el bloque con `/give @p structure_block`, ponlo en modo cargar (Load), escribe el nombre del archivo sin `.nbt` y pulsa cargar. Si solo aparece el contorno, pulsa otra vez. El nombre se guarda en minúsculas, con `_` en lugar de espacios y otros caracteres.

### Estatuas en varias piezas

Un bloque de estructura carga como máximo 32 bloques por lado antes de 1.16 y 48 desde 1.16. Si la estatua es mayor en cualquier dirección, se escriben `nombre_1.nbt`, `nombre_2.nbt`, etc. y `nombre_posiciones.txt`, con la posición `x y z` de cada pieza respecto a la esquina de la estatua (la de x, y, z menores: abajo, al oeste y al norte). Solo las piezas listadas en ese archivo son de la estatua: cualquier otro `nombre_N.nbt` de la carpeta es de una exportación anterior (no se borra). Antes de 1.16, incluso la escala 1 con relieve puede salir en dos piezas.

Para colocarlas:

1. Elige las coordenadas de la esquina, `X Y Z`.
2. Empieza por la pieza de número más alto y termina por la 1.
3. Para cada pieza con posición `x y z`, pon el bloque de estructura en `X+x`, `Y+y-1`, `Z+z`, deja la posición relativa en `0 1 0`, la rotación y el espejo sin cambios, y carga.
4. Rompe el bloque de estructura antes de seguir con la siguiente. En las piezas de abajo queda un hueco en el suelo que puedes volver a tapar.

El orden inverso evita que el bloque de estructura ocupe el sitio de un bloque ya colocado.

## Limitaciones

- Los archivos exportados **todavía no se han probado dentro del juego**. Pruébalos en una copia del mundo o en un mundo de prueba.
- Los colores de los bloques salen de las texturas de 26.4. En versiones antiguas (sobre todo antes de 1.14) alguna textura era distinta y el parecido puede ser menor.
- Con la segunda capa en relieve, las aristas y esquinas de cada parte del cuerpo quedan sin rellenar.
- Solo bloques completos: ni losas ni escaleras.
- Solo la skin actual de una cuenta de Java. No se pueden cargar PNG locales ni skins de Bedrock.
- No se admiten skins HD (más de 64x64).
