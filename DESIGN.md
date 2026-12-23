# Diseño de WorkStudio

Idea: **un tablero de conexiones**. Cada app es un cable que se enchufa a un solo servidor MCP, y ese servidor se enchufa a tus IAs. El dibujo siempre es el estado real.

- **Color.** Fondo gris neutro, tinta `#111`, tarjetas blancas y un naranja de marca `#f04e14`. Cables: brain negro, OpenCue `#1f6bff`, Lumina `#ffd21f`, OpenBlocks `#0f9d63`, Spaces `#f2549f`. El color es relleno, nunca texto ni borde fino. Rojo solo para errores y acciones que borran.
- **Letra.** Archivo (ancho 94 a 100 %) y JetBrains Mono. Las dos van con la app y con el sitio.
- **Forma.** Radio 6 px, bordes de 1,5 px (2 px en el sitio), sin degradados, sombras solo en menús y ventanas.
- **Controles.** 36 px en la app, 44 px en el sitio. El botón principal es de tinta. Lo elegido se pinta de tinta.
- **Estado.** Círculo lleno = corriendo, hueco = detenido, punteado = no instalado. Siempre con la palabra.
- **Cables.** De color = conectada y corriendo. Blanco = conectada y detenida. Sin cable = fuera del MCP.
- **Movimiento.** 120 a 220 ms con `cubic-bezier(.23, 1, .32, 1)`, solo `transform` y `opacity`. Nada animado en atajos de teclado. Con movimiento reducido todo queda quieto y completo.
- **Textos.** Español rioplatense e inglés, oraciones cortas, sin rayas largas ni etiquetas arriba de los títulos.

Dónde está: `apps/desktop/src/styles/app.css` y `apps/desktop/src/components/Bay.tsx` (app), `site/assets/site.css` y `site/assets/site.js` (sitio).
