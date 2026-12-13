# statues-mc v3: color, poses y herramientas

Amplía v1 y v2. Pedido: mejorar cómo se eligen los bloques a partir de los colores, poses, y sostener pico y espada de diamante y netherita hechos con bloques. Detalles decididos por Claude.

## Color
- El problema: se compara solo el color medio; texturas ruidosas y tonos teñidos ganan.
- Distancia perceptual que pese más tono/croma (grises y piel no deben salir teñidos) y penalice la variación interna de la textura (dato nuevo por bloque, calculado por el extractor).
- Estilo de color: **Fiel** (por defecto), **Liso** (penaliza mucho más el ruido), **Tramado** (dithering estable en 3D, sin parpadeo al regenerar).
- Se comprueba con casos concretos: piel, grises, negro, blanco y colores saturados.

## Poses
- Cabeza, brazos y piernas rotan sobre su articulación; la segunda capa acompaña a su parte.
- Predefinidas: De pie (idéntica a hoy), Caminando, Saludando, Atacando, Minando, Sentado, Brazos arriba. Más controles de ángulo por parte y "Restablecer".
- Sin huecos en las piezas rotadas; la estatua sigue siendo una pieza unida por caras; cáscara hueca como hoy.

## Herramientas
- Ninguna, pico o espada; diamante o netherita; mano derecha o izquierda (o las dos, independientes).
- Forma: píxeles del icono del objeto (`textures/item/*.png` del jar, descargado en la máquina del usuario como las demás texturas), extruido 1 píxel de grosor, en la mano y con la inclinación del juego. Sin texturas, un dibujo propio equivalente.
- Los bloques del objeto salen de la paleta activa, con opción "usar bloques reales" (bloque de diamante / netherita para la hoja), aunque no estén en la paleta, si la versión los tiene.

## Restricciones
Las de v1 y v2: un único BlockGrid para vista, capas, materiales y exportación; nada que no exista en la versión; pintura y progreso guardados no se pierden (la pose y las herramientas forman parte de la identidad de la estatua; con pose "De pie" y sin herramientas la identidad es la actual); español en la interfaz; sin pánicos.
