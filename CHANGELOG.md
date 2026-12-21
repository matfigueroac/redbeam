# Cambios de RedBeam

## 0.4.1

- Zoom más rápido y preciso bajo el cursor. Los atajos de zoom del plano mantienen el tamaño de la interfaz.
- La barra inferior indica cuándo la página está ajustada, mantiene fijo el ancho del porcentaje y muestra botones de zoom cuando hay espacio.
- El campo de página selecciona el número al recibir foco y avisa si está fuera de rango.
- La grilla dibuja solo las líneas visibles. Al cerrar la vista dividida, el zoom vuelve al panel principal.

## 0.4.0

- Autoguardado local cada 30 segundos si hay cambios. Al reiniciar, puedes recuperar cada plano en una copia editable, dejarlo para más tarde o descartar la copia.
- Al elegir guardar y cerrar, RedBeam espera a que termine el guardado. Si cancelas o falla la escritura, el plano sigue abierto.
- En **Buscar** (`Ctrl+F`), el OCR de Windows reconoce una lámina escaneada o el documento entero. Los resultados se combinan con el texto del PDF durante la sesión.
- La búsqueda reutiliza el índice de marcas entre consultas. La lista de marcas filtra los resultados anteriores al ampliar una consulta. Las láminas vecinas esperan a estar visibles para extraer la geometría de ajuste.
- En ventanas pequeñas, el menú **Más** reúne los controles secundarios de la barra inferior y la lista de marcas se adapta al espacio disponible.
- Actualización de dependencias compatibles y normalización del formato del código Rust.

## 0.3.0

- La lista de marcas (`F8`) muestra cuántas filas coinciden, permite quitar todos los filtros y exporta la vista en el orden elegido. **Archivo** conserva la exportación completa.
- Los filtros reutilizan las mediciones y el orden de la lista. El CSV se calcula y escribe en segundo plano. Longitudes y perímetros tienen totales separados.
- Nuevo inicio con vista previa del plano de ejemplo, apertura de varios PDF en cola, búsqueda en texto y marcas, y modo enfoque con `F11`.
- Mejoras de navegación y miniaturas, edición de grupos, respeto de bloqueos y recuperación de la selección al deshacer.
- Comparación, superposición y procesamiento por lotes en segundo plano.

## 0.2.2

- RedBeam pasa a ser el nombre de la app y del instalador. Las instalaciones existentes conservan sus preferencias y siguen recibiendo actualizaciones.

## 0.2.0

- Primera versión preparada para distribución en Windows x64, con instalador por usuario en español e inglés.
- Visor PDF con pestañas, tema claro y oscuro, plano de ejemplo, anotaciones y tabla de marcas.
- Mediciones con escala por lámina, calibración, conteo, precio unitario y exportación CSV y JSON.
- Comparación visual de revisiones, operaciones de página y exportación de PDF aplanados.
- Aviso automático al iniciar cuando se publica una versión nueva en GitHub, con descarga verificada y acceso al instalador desde RedBeam.
