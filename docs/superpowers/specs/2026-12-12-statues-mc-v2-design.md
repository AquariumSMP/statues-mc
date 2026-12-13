# statues-mc v2: texturas, paletas y modo construcción

Amplía el diseño `2026-12-12-statues-mc-design.md`, que sigue vigente. Pedido del usuario: texturas correctas, modo para armar paletas propias viendo los bloques, reemplazar bloques, app completa y personalizable, lista para construir en survival. Las decisiones de detalle son de Claude (el usuario pidió hacerlo directamente).

## Alcance
1. **Texturas reales.** La primera vez se descarga el `client.jar` de la última versión desde Mojang (piston-meta), se extraen solo las texturas de la tabla y se guardan en la caché del usuario. No se distribuye ninguna textura. Sin red o si falla, se usan los colores planos actuales y se puede reintentar. Caras distintas (arriba/lado/abajo) cuando el bloque las tiene.
2. **Editor de paletas.** Rejilla de iconos con todos los bloques de la versión elegida, buscador, marcar/desmarcar uno o por familia, "solo estos". Paletas con nombre: guardar, cargar, duplicar, borrar; importar/exportar como JSON. Sustituye a la lista de exclusiones.
3. **Reemplazos.** "Cambiar X por Y" en toda la estatua, desde la lista de materiales o el 3D; lista visible y reversible. Y pintar bloques sueltos haciendo clic en el 3D (con deshacer). La pintura suelta se descarta, con aviso, si cambia la geometría (skin, escala, capa, interior).
4. **Guía de construcción.** Vista por capas (de abajo arriba): plano 2D con iconos, coordenadas relativas, materiales de la capa, capa anterior atenuada, marcar capas hechas. El 3D puede mostrar solo hasta la capa actual.
5. **Persistencia.** Ajustes, último usuario, paletas y progreso de capas se conservan entre sesiones (archivos JSON en la carpeta de configuración del usuario; un archivo dañado se ignora con aviso, sin pisarlo).

## Restricciones
- Lo que se ve (3D, capas, materiales) es exactamente lo que se exporta: un único `BlockGrid` final, con reemplazos y pintura aplicados.
- Un reemplazo o una paleta nunca puede introducir un bloque que no existe en la versión elegida.
- Interfaz en español, código en inglés, sin pánicos por datos externos.

## No objetivos
Poses, Bedrock, PNG local, editar la forma de la estatua (añadir o quitar bloques).
