<p align="center">
  <img src="assets/redbim_icon.png" alt="Logo de RedBeam" width="92">
</p>

# RedBeam

**Revisa, anota y cubica planos PDF en Windows.** RedBeam es una aplicación de escritorio en español para arquitectura, ingeniería y construcción. Trabaja con formatos ISO y unidades métricas de forma predeterminada y admite unidades imperiales.

[Descargar para Windows x64][descarga] · [Microsoft Store][store] · [Ver versiones][versiones] · [Guía de funciones](docs/funciones.md)

![RedBeam con el plano de cubierta y sus marcas de ejemplo](docs/img/plano-demo.jpg)

## Instalar y actualizar

Puedes instalar RedBeam desde [Microsoft Store][store]. La tienda gestiona las actualizaciones de esa edición. Para instalarlo desde GitHub, sigue estos pasos.

1. Descarga [`RedBeam-Setup-x64.exe`][descarga] y ábrelo. El instalador crea un acceso en Inicio para tu usuario y ofrece un acceso en el escritorio.
2. Abre **RedBeam** desde Inicio. En **Archivo → Abrir plano de ejemplo**, puedes practicar con tres láminas y marcas incluidas.
3. Al abrir RedBeam, la app busca versiones nuevas en GitHub. Si hay una, elige **Descargar actualización**, guarda tus planos y selecciona **Abrir instalador**. La actualización conserva los planos y las preferencias.

Compatible con **Windows 10 22H2 y Windows 11 en x64**. La desinstalación está disponible en **Configuración → Aplicaciones**. El instalador inicial carece de firma Authenticode y Windows puede mostrar una advertencia de SmartScreen. En cada versión encontrarás `SHA256SUMS.txt` para verificar la descarga. [Información de Microsoft sobre SmartScreen](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation)

## Qué puedes hacer

- **Revisar planos.** Abre varios PDF en pestañas, navega por miniaturas y compara revisiones mediante una superposición de diferencias.
- **Anotar sobre la lámina.** Agrega notas, flechas, nubes y sellos. Abre la lista con **F8** para buscar, ordenar y exportar las marcas filtradas. Usa **F11** para revisar el plano sin paneles.
- **Cubicar y presupuestar.** Calibra la escala con dos puntos, mide longitudes, áreas o volúmenes y registra conteos y precios unitarios. Exporta a CSV para Excel.
- **Preparar entregas.** Combina, extrae y reorganiza páginas. Exporta PDF aplanados para fijar las marcas en la lámina.

La versión **0.4.1** agiliza el zoom y mejora la navegación entre láminas. Usa **Ctrl+F → OCR** para buscar en escaneos con el motor local de Windows. RedBeam también guarda copias de recuperación de los planos con cambios cada 30 segundos. [Cómo recuperar un plano](docs/funciones.md#trabajo-con-planos).

![Pantalla de inicio de RedBeam con acceso al plano de ejemplo](docs/img/inicio.jpg)

RedBeam trabaja con tus archivos localmente. Puedes volver a consultar GitHub desde **Ayuda → Buscar actualizaciones**. El [`PDF de ejemplo`](samples/plano_demo_chile.pdf) también está en el repositorio.

## Desarrollo

- [Compilar, empaquetar y publicar](docs/publicar.md)
- [Historial de cambios](CHANGELOG.md)
- [Reportar un problema][problemas]

Código bajo [licencia MIT](LICENSE). Los avisos de dependencias se incluyen en el instalador.

[descarga]: https://github.com/matfigueroac/redbeam/releases/latest
[store]: https://apps.microsoft.com/detail/9MXXPBPXQ8TK
[versiones]: https://github.com/matfigueroac/redbeam/releases
[problemas]: https://github.com/matfigueroac/redbeam/issues
