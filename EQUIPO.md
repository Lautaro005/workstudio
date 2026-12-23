# Bitácora del rediseño (rama redesign-test)

1. **Taste (dirección).** Tablero de conexiones, paleta y letra aprobadas por Lautaro. Los logos cambian de color, no de forma. No tocar: nombres de las apps, anclas y URLs del sitio.
2. **Impeccable (producto).** Sistema de variables nuevo, inicio con el tablero real, Ajustes → Permisos, estados vacíos y de error, claro y oscuro. Contraste de texto medido: 4,5:1 o más en todas las vistas. En el sitio: capturas reales de la app con datos de ejemplo en vez de dibujos, y la caja de instalar ahora instala las cinco apps.
3. **Emil Kowalski (interacción).** Los cables se enchufan una vez al abrir el sitio (620 ms, explica la idea) y responden al clic en 280/200 ms, siempre interrumpibles. En la app no hay animaciones de entrada.
4. **Scroll Craft (recorrido).** App: nivel funcional. Sitio: completo, con un solo momento principal: al bajar, el servidor se enchufa a cada agente. Scroll nativo; los textos de cada captura acompañan mientras se ve.
5. **Playwright (control).** 390, 768, 1280 y 1440 px, claro y oscuro, español e inglés, teclado, movimiento reducido, sin errores de JavaScript ni scroll horizontal.

**Pendiente:** probar en una Mac real los permisos y los íconos nuevos; subir versión y CHANGELOG cuando se apruebe.
