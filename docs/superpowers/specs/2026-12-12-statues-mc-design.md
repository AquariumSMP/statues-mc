# statues-mc: diseño

## Intención
Aplicación de escritorio que, a partir del username de un jugador de Minecraft, genera una estatua 3D de su skin (con la segunda capa) hecha de bloques, para **construirla en survival**. El usuario la ajusta viéndola en 3D, consulta cuánto material necesita y la exporta.

## Objetivos
- Username (Java) -> skin completa, incluida la segunda capa.
- Versiones de Minecraft seleccionables, de **1.12.2 hasta las más recientes**.
- Ajustar tamaño, segunda capa, colores y bloques permitidos con vista previa 3D.
- Lista de materiales.
- Exportar a `.litematic`, `.schem` / `.schematic` y `.nbt`.
- Linux y Windows.

## No objetivos (decisión propuesta; cambiable)
- Poses distintas de la de pie.
- Skins de Bedrock, o cargar un PNG local.
- Escribir directamente en mundos, datapacks o `.mcfunction`.
- Escalas fraccionarias, dithering, bloques no completos (losas, escaleras).
- Interfaz de línea de comandos.

## Anti-objetivos
- Proponer bloques que no existen en la versión elegida o que no se consiguen en survival.
- Exportar un archivo que la herramienta destino no abre.
- Una vista previa que no coincida bloque a bloque con lo exportado.

## Restricciones
- Red solo para obtener la skin: API pública de Mojang (username -> UUID en `api.mojang.com`, UUID -> perfil con la URL de la skin y el modelo en `sessionserver.mojang.com`). Errores claros: usuario inexistente, sin skin propia, sin red, límite de peticiones (429).
- No se distribuyen texturas de Mojang; solo una tabla de colores medios ya calculados.
- La carpeta no es un repositorio git todavía.

## Enfoques considerados
- **A. Solo terminal.** Lo más pequeño, pero para ver cada ajuste hay que abrir el juego.
- **B. Terminal + vista previa en el navegador.** Visor 3D con poco código. Era mi recomendación.
- **C. Aplicación de escritorio. Elegida por el usuario.** Ventana propia; más trabajo, sobre todo el visor 3D.

Lenguaje: **Rust** (decisión mía; el usuario admitía Rust o Go). `egui`/`eframe` permite la ventana y el 3D en un ejecutable sin depender de un toolkit del sistema.

## Diseño

### Pantalla
```
┌─ Usuario: [Notch     ] [Cargar] ──────────────────────┐
│ Versión   [1.21 ▾]     │                              │
│ Escala    [2] (64 alto)│                              │
│ 2ª capa   [relieve ▾]  │      estatua en 3D           │
│ Interior  [hueco ▾]    │   (girar, zoom)              │
│ Brillo / contraste /   │                              │
│ saturación             │                              │
│ Familias [x]lana ...   │                              │
│ Excluir bloques        ├──────────────────────────────┤
│ [Exportar ▾]           │ Materiales: bloque, total,   │
│                        │ stacks + resto               │
└────────────────────────┴──────────────────────────────┘
```
La descarga no congela la ventana.

### Modelo
- Skin 64x64, brazos normales (4 px) o finos (3 px) según el perfil. Skins antiguas 64x32: brazos y piernas reflejados, solo capa de gorro.
- Escala = bloques por píxel, entero de 1 a 8. A escala 1 mide 32 de alto, 16 de ancho (14 con brazos finos) y 8 de fondo, sin contar el relieve.
- Segunda capa: **relieve** (por defecto; un bloque hacia fuera donde el píxel no es transparente), **plana** (pintada sobre la capa base) u **oculta**. Si el relieve de una parte cae dentro de otra parte, gana la capa base.
- Píxeles semitransparentes: opaco si alfa >= 128. La capa base siempre es opaca.
- Interior: hueco (cáscara de 1 bloque del conjunto, no de cada parte; por defecto) o macizo. El relleno del macizo es un único bloque barato, incluido en los materiales.
- Si la estatua supera la altura de mundo de la versión elegida, se avisa.
- La estatua mira al sur.

### Bloques y color
- Tabla escrita en el programa: id moderno, versión en que apareció, id+data de 1.12.2 (si existía), color medio RGB, familia.
- Solo cubos completos, opacos, sin gravedad y sin bloque-entidad. Caras no uniformes (troncos, etc.) fuera.
- Familias: lana, hormigón, terracota, madera (tablones), piedra, otros, y **caros** (minerales, netherita...), desactivada por defecto.
- Color más cercano en espacio OKLab. Brillo, contraste y saturación se aplican a la skin antes de elegir bloque.
- Se puede excluir cualquier bloque suelto; el programa elige el siguiente más parecido. Si no queda ningún bloque permitido, no se exporta y se avisa.
- Cobre, si se incluye: solo variantes enceradas, para que no cambie de color.
- Colores sacados una vez del jar del cliente con un script de desarrollo que no forma parte de la aplicación.

### Exportación
| Formato | Versiones | Uso |
|---|---|---|
| `.litematic` | todas | Litematica |
| `.schem` (Sponge v2) | 1.13+ | WorldEdit |
| `.schematic` (MCEdit) | 1.12.2 | WorldEdit 1.12 |
| `.nbt` (estructura) | todas | bloques de estructura |

- El menú solo ofrece los formatos válidos para la versión elegida.
- El bloque de estructura carga como máximo 32³ antes de 1.16 y 48³ desde 1.16. Si la estatua es mayor, se exportan varios `.nbt` numerados más un texto con la posición de cada uno.
- Cada versión ofrecida lleva su `DataVersion` en los archivos.
- Los detalles de cada formato, en especial el `.litematic` de 1.12.2, se verifican contra la documentación o el código de la herramienta antes de implementarlos.

### Comprobaciones
- Tests del modelo (dimensiones por escala, brazos finos, hueco/macizo, segunda capa) con una skin de prueba propia.
- Test de ida y vuelta por formato: exportar, volver a leer, mismos bloques.
- Tabla de bloques: cada versión tiene paleta no vacía y todo bloque de 1.12.2 tiene id+data.
- Comprobación manual del usuario: abrir los archivos en el juego (1.12.2 y una reciente) y probar en Windows.

## A criterio de quien implemente
Librerías concretas (HTTP, PNG, NBT, gzip), cómo dibujar el visor 3D, estructura de módulos, cómo compilar el ejecutable de Windows.
