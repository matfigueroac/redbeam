# Funciones de RedBeam

## Funcionalidades Implementadas

### Trabajo con planos

- **Autoguardado y recuperación**. RedBeam guarda una copia local de cada plano con cambios confirmados, en intervalos de 30 segundos. Termina de editar las notas y pulsa `Ctrl+S` para guardar el archivo. Los cambios posteriores a la última copia pueden perderse en un cierre inesperado.
- **Al reiniciar**, elige **Recuperar** para abrir la copia sin modificar el original. Usa **Guardar como** para conservarla. **Más tarde** deja la copia para el próximo inicio. **Descartar** pide confirmación. Al guardar el documento o descartar los cambios, RedBeam retira la copia. Las copias contienen el PDF completo y se guardan sin cifrado adicional en `%LOCALAPPDATA%\RedBIM\RedBIM\data\Recovery` en la instalación clásica.
- **Ventanas pequeñas**. En la barra inferior, **Más** agrupa vista dividida, navegación y ajustes de dibujo. La ventana admite desde 740 × 470 puntos lógicos y conserva la escala de Windows.
- **Abrir varios PDF** con `Ctrl+O` o arrastrándolos a la ventana. Se abren por orden, cada uno en su pestaña. Si falla un archivo, se continúa con el siguiente.
- **Enfoque** con `F11`. Oculta las herramientas y los paneles para ampliar el área de lectura. Pulsa otra vez `F11` para volver. `Inicio` y `Fin` llevan a la primera y última página.
- **Desplazamiento preciso** desde el menú **Selección** de la barra superior. Introduce X e Y en milímetros del papel y pulsa **Aplicar desplazamiento**. Los valores positivos mueven hacia la derecha y hacia abajo. La escala de la obra no cambia.
- **Edición con bloqueos**. `Ctrl+X` corta las marcas editables. `Ctrl+V` pega con desplazamiento y `Ctrl+Mayús+V` conserva la posición. Deshacer recupera también la selección.
- **Restaurar la caja** requiere confirmar el reemplazo de los conjuntos personalizados. Exporta los conjuntos que quieras conservar antes de restaurar.

### 1. Comentarios, Flechas, Nubes y Marcas
- **Buscar en el plano** (`Ctrl+F`). Escribe texto, una medida o un código. Filtra por marcas o texto PDF y recorre los resultados con `Enter` y `Mayús+Enter`. Cada marca o lámina aparece una vez.
- **Buscar en escaneos**. En el panel de búsqueda, elige **OCR → Lámina** o **Todo el PDF**. Windows procesa las imágenes en el equipo, con un idioma de reconocimiento instalado. Puedes cancelar con `Esc`. El texto se usa para buscar durante la sesión y se elimina al cerrar o cambiar el contenido de las páginas. No se añade una capa de texto al PDF. Comprueba las cifras y cotas contra el plano original.
- **Notas adhesivas** (`N`) con 15 estilos de ícono y editor junto a la nota. Haz clic en el plano, escribe y pulsa **Guardar**. Pasa el mouse sobre el ícono para leer la nota o haz clic para editarla. Guarda el PDF para conservar el comentario al cerrarlo.
- **Notas y textos** en la barra derecha. Enumera las marcas con texto de todo el PDF en orden de creación. Haz clic en una fila para ubicar y seleccionar su marca.
- **Cuadros de texto** (`T`) con formas configurables (Rectángulo, Círculo/Óvalo, Triángulo, Hexágono) y **Máquina de escribir** (`W`).
- **Llamadas con flecha (`Callout`, `Q`)**: punta de flecha, codo articulado, caja de texto con ajuste automático y edición directa en el plano con doble clic.
- **Nube (`C`)** (arrastrar rectángulo o clic a clic poligonal con cierre por doble clic / `Enter`) y **Nube+ (`K`, nube con llamada y comentario pareado)** con arcos semicirculares hacia el exterior.
- **Flechas (`A`), Líneas (`L`), Polilíneas (`Shift+N`), Arcos de 3 puntos (`Shift+C`), Rectángulos (`R`), Elipses (`E`), Polígonos (`P`), Lápiz mano alzada, Resaltador (`H`), Sellos (`S`), Imágenes (render real PNG/JPEG y PDF aplanado) e Instantánea (`G`, captura al portapapeles PNG)**.
- **Alineación y distribución múltiple**: alinear a izquierda/centro/derecha/arriba/medio/abajo y distribuir horizontal/verticalmente desde el menú `Editar` o menú contextual.
- **10 estilos de extremos de línea**: Ninguno, Flecha abierta/rellena, Flecha invertida, Diagonal (`/`), Tope, Círculo, Cuadrado, Diamante.
- **Patrones de achurado**: Diagonal 45°, Diagonal 135°, Cuadrícula 45°, Horizontal y Vertical, con recorte automático de descuentos (*cutouts*).
- **Hilo de respuestas, Estado** (`Pendiente`, `Aceptado`, `Rechazado`, `Completado`, `Anulado`) y **Capas** independientes.

### 2. Escala, Calibración y Mediciones
- **Detección de escala por lámina** al abrir un PDF, desde sus datos de medición o desde texto seleccionable como `ESCALA 1:100`. Si el texto indica escalas distintas, la lámina queda disponible para calibración manual.
- **Calibración de escala en 2 puntos** con **lupa de precisión en vivo**, **banner rápido de calibración** sobre planos sin escala (`1:50`, `1:100`, `1:200`) y aplicación por página, rango (`"1, 3-5"`) o documento completo.
- **Escala X / Y independiente** y **Viewports de escala editables** dentro de una misma lámina (por ejemplo, planta `1:50` con detalle `1:20` en la misma hoja).
- **Herramientas de medición y presupuesto**:
  - **Longitud (`Shift+L`)** con líneas de extensión, desfase ajustable y pendiente/desnivel opcional
  - **Polilongitud** y **Perímetro (`Shift+P`)** con **altura de muro y Área de muro (`m²`)** y cotas por segmento opcionales
  - **Área (`Shift+A`)** y **Volumen (`Shift+V`)** con soporte de **Recortes / Descuentos (`Cutout`)** y profundidad en metros
  - **Ángulo (`Shift+G`)**, **Radio (`Shift+U`)**, **Diámetro** y **Conteo (`Shift+O`)** numerado
  - **Precio unitario (`$`) y subtotal de cubicación** en Propiedades, Lista de marcas y CSV
  - **Dibujo a escala exacto** (rectángulo por ancho y alto en `m`/`cm`/`mm`/`ft-in`)
  - **Leyenda de mediciones** viva sobre la lámina

### 3. Productividad y Motor PDF Nativo
- **Motor PDF 100% puro Rust** (`hayro` + `lopdf`, sin dependencias externas ni DLLs):
  - Renderizado por **tiles de alta resolución** al hacer zoom profundo.
  - **Snap al Contenido PDF** (`hayro_interpret::Device` extrayendo vértices, puntos finales y puntos medios de la geometría vectorial del plano), **Snap a Marcas**, **Snap a Grilla** y bloqueo ortogonal 45°/90° con `Shift`.
  - **Comparación de documentos PDF** (superposición visual rojo/azul de cambios + nubes automáticas de diferencias), **Combinar PDFs** y **Extraer página actual**.
  - Guardado con **`/Annots` + `/AP` (Appearance Streams) + `/VP` + `/Measure` estándar ISO 32000-1** más estado lossless **`/RedBIMState`**.
  - Exportación a **PDF Aplanado** (marcas y mediciones dibujadas vectorialmente en el flujo de página) y **CSV / JSON**.
- **Caja de herramientas (`Tool Chest`)**: `Mis herramientas` (atajos `1`–`8`), `Recientes`, `Arquitecto revisor`, `Contratista revisor`, `Ingeniero revisor`, `Mediciones generales (Chile)` y `Símbolos y sellos`, con soporte de **Modo Dibujo / Modo Propiedades** y persistencia local.
- **Lista de marcas** desde **Marcas** (`F8`). Busca por texto, filtra por estado o limita la vista a la lámina actual. Haz clic en el encabezado para ordenar y en una marca para localizarla. **Quitar filtros** recupera la lista completa. El contador y los totales corresponden a las filas que cumplen los filtros. La longitud y el perímetro se suman por separado.
- **Exportar vista CSV** guarda todas las filas que cumplen los filtros en el orden elegido, incluidas las que quedan fuera de pantalla. Usa punto y coma para Excel en Chile. Para incluir todas las marcas, usa **Archivo → Exportar todas las marcas**. Espera el aviso de finalización antes de abrir el archivo.
- **Procesamiento en segundo plano** para cambios de color, censura, encabezados y reducción de tamaño. **Cancelar** o `Esc` descarta la operación en curso y conserva el documento. Las imágenes insertadas conservan el archivo original y generan su vista previa en segundo plano.
- **Estilo** en la barra superior reúne color, relleno y opciones de trazo. Al seleccionar una flecha, esas opciones aparecen también junto a la marca. Al abrir un plano se ajusta al área del visor hasta cambiar el zoom o desplazar la vista.
- **Vista dividida** vertical u horizontal con cámaras independientes, **Atenuador (`Dimmer`)**, **Miniaturas**, **Capas**, **Marcadores**, **Búsqueda de texto en PDF y marcas**, y **Temas Oscuro y Claro**.

---

## Atajos de Teclado Principales

| Atajo | Acción |
| :--- | :--- |
| `V` / `Esc` | Seleccionar / Cancelar herramienta |
| `N` / `T` / `W` | Nota / Cuadro de texto / Máquina de escribir |
| `Q` / `C` / `K` | Llamada (`Callout`) / Nube / Nube+ |
| `A` / `L` / `R` / `E` / `P` | Flecha / Línea / Rectángulo / Elipse / Polígono |
| `H` / `S` / `G` | Resaltador / Sello / Instantánea PNG al portapapeles |
| `Shift+L` / `Shift+P` / `Shift+A` / `Shift+V` | Longitud / Perímetro / Área / Volumen |
| `Shift+G` / `Shift+U` / `Shift+O` | Ángulo / Radio / Conteo |
| `1` – `8` | Activar herramienta de *Mis herramientas* |
| `Doble clic` sobre texto/nota | Editar comentario directamente en el plano |
| `Rueda` / `Espacio + Arrastrar` | Zoom al cursor / Desplazar lámina |
| `Ctrl+O` / `Ctrl+S` / `Ctrl+Z` / `Ctrl+Y` | Abrir / Guardar / Deshacer / Rehacer |
| `Ctrl+0` / `Ctrl+1` | Ajustar página / Zoom 100% |
