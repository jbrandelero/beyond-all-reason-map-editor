<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Cartograph

Un editor de mapas para [Beyond All Reason](https://www.beyondallreason.info), en un solo programa.<br>Modela el terreno, reparte metal y bases, prueba las rutas y exporta el `.sd7` terminado.

[![Build](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml/badge.svg)](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/jbrandelero/beyond-all-reason-map-editor?color=ff8a3d)](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)
[![GPL v2+](https://img.shields.io/badge/license-GPL--2.0--or--later-4f9be0)](LICENSE)

[English](README.md) · [Português](README.pt-BR.md) · **Español**

<img src="docs/editor-es.png" alt="El editor con un mapa de valle generado, en 3D">

</div>

Hacer un mapa para BAR suele exigir varias herramientas: una para el terreno, otra para pintar, otra para compilar y un editor de texto para los ajustes. Cartograph lo hace todo en una ventana, y la simetría que elijas se aplica a todo lo que hagas. Funciona en Windows, Linux y macOS, en inglés y español.

## Descargar

| | |
|---|---|
| **Windows** | `windows-x64.zip` |
| **Linux** | `linux-x64.tar.gz` |
| **macOS** | `macos-universal.zip` |

**[Descarga la última versión](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)**. Descomprime el archivo y abre `bar-map-editor`. No hay que instalar nada. Necesita OpenGL 3.3.

Los programas no están firmados. En Windows, elige **Más información → Ejecutar de todas formas** la primera vez. En macOS, intenta abrir la app una vez y luego autorízala en **Ajustes del Sistema → Privacidad y seguridad**.

## Tu primer mapa

1. Pulsa **Mapa nuevo**, elige tamaño y relieve, y pulsa **Generar mapa**. Obtienes terreno, bases, metal, géiseres, árboles y hierba, todo equilibrado.
2. Cambia lo que quieras. El botón izquierdo usa la herramienta, el derecho gira la cámara y la rueda acerca.
3. Abre **Rutas** y comprueba que los vehículos llegan a todas las bases.
4. Pulsa **Exportar .sd7**. La lista muestra lo que falta. Si BAR está instalado en su carpeta habitual, **Instalar en BAR** pone el mapa directamente en el juego.

Para ver la interfaz en español, elige **ES** en la barra superior.

## Juega en línea

Skirmish acepta cualquier mapa de tu carpeta, pero las salas en línea solo ofrecen mapas que el equipo de BAR ha añadido al juego. Para incluir el tuyo:

1. Juega en él una partida completa en Skirmish y repasa la [lista de control](https://www.beyondallreason.info/guide/map-checklist).
2. Entra en el **[Discord de BAR](https://discord.gg/beyond-all-reason)**, abre el canal **#mapping**, crea un hilo para tu mapa y adjunta el `.sd7`.
3. Menciona a **@mapper** en el hilo y mejora el mapa con las opiniones.
4. Cuando esté listo, pide allí la revisión formal y adjunta el `.sd7` final. Dos revisores deben aprobarlo. Mira [cómo funciona la revisión](https://www.beyondallreason.info/guide/map-reviews-process).

El editor muestra estos pasos después de cada exportación y en **Ayuda → Publicar tu mapa en BAR**.

## Qué hace

| | |
|---|---|
| **Terreno** | Elevar, bajar, suavizar, nivelar, rampa, ruido, terrazas, erosión y sellos, también con tus imágenes en grises. Seis formas de pincel, dos de ellas dibujadas de nuevo en cada uso |
| **Generar** | Valles, islas, cañones, mesetas, cráteres o terreno llano, con erosión de lluvia. El generador abre pasos hasta conectar todas las bases |
| **Textura** | Cuatro capas que siguen la pendiente y la altura, más pintura a mano. Usa tus colores, imágenes repetibles o una textura terminada. Pinta cuánto brilla el suelo |
| **Metal** | Yacimientos y géiseres, con el rendimiento de cada uno. El metal expuesto se pinta bajo cada yacimiento. Colócalos a mano o repártelos por igual |
| **Objetos** | Árboles, rocas y cristales que ya trae el juego, más árboles frondosos, abedules, palmeras, helechos, plantas alienígenas y peñascos hechos para el editor. Importa tus modelos `.glb`, `.gltf`, `.obj` o `.s3o`, o aprovecha los de otro mapa. Mira cuánto metal y energía da cada grupo al reciclarlo, en las mismas zonas que dibuja el juego. Pon unidades y edificios para juzgar la escala del mapa |
| **Inicios** | Posiciones y áreas de inicio para hasta 16 equipos. Las áreas pueden ser polígonos, y cada número de equipos puede tener las suyas |
| **Tipos y hierba** | Velocidad por tipo de terreno y densidad de la hierba |
| **Ambiente** | Sol, niebla, viento, marea, agua, lava y cielo, con seis ajustes listos |
| **Rutas** | Por dónde pasan vehículos, bots y todoterrenos, y el camino más corto entre dos puntos |

Espejo, rotación, cuatro esquinas y diagonal funcionan en todos los modos. Todo se puede deshacer, y una copia automática protege lo que no se ha guardado.

<table>
<tr>
<td width="50%"><img src="docs/features.png" alt="Objetos, con un árbol importado"><br>Objetos, con un árbol importado</td>
<td width="50%"><img src="docs/pathing.png" alt="Prueba de ruta para vehículos"><br>Prueba de ruta para vehículos</td>
</tr>
<tr>
<td><img src="docs/environment.png" alt="El ajuste de lava"><br>El ajuste de lava</td>
<td><img src="docs/about.png" alt="Versión y enlaces"><br>Versión y enlaces</td>
</tr>
</table>

## Archivos

| | Abre | Guarda |
|---|:-:|:-:|
| Proyecto `.barmap` | ✓ | ✓ |
| Mapa `.sd7` | ✓ | ✓ |
| `.smf` con su `.smt` | ✓ | |
| Imágenes de altura, textura, metal, tipos e hierba | ✓ | ✓ |
| Modelos `.glb` `.gltf` `.obj` `.s3o` | ✓ | |

También puedes soltar cualquiera de ellos en la ventana. El mapa exportado contiene `.smf` y `.smt`, mapas de normales, especular y splat, cuatro texturas de detalle, hierba, áreas de inicio, ajustes de lava y `mapinfo.lua`.

## Atajos

| | |
|---|---|
| Arrastrar con el derecho / con el medio / rueda | Girar / mover / acercar |
| `WASD` | Mover la cámara |
| `Ctrl` + rueda, o `[` `]` | Radio del pincel |
| `Shift` + rueda | Fuerza del pincel |
| `1` a `0` | Modos, de arriba abajo |
| `V` | 3D o vista superior |
| `Alt` + clic | Nivelar: tomar la altura bajo el puntero |
| `F1` | La lista completa |

## Conviene saber

- Los mapas exportados se cargaron en el motor Spring 106, antecesor del Recoil que usa BAR, y se leyeron con el conversor de mapas del propio BAR. Juega tu mapa en BAR antes de publicarlo.
- Abrir un `.sd7` conserva terreno, metal, objetos, modelos, inicios y ajustes. Una copia tiene la misma textura del suelo y los mismos mapas de relieve y de brillo del original donde no pintaste. Los scripts, como los efectos de clima, no se conservan.
- El lobby de BAR toma las áreas de inicio de su propia base de mapas. Las áreas que dibujas viajan en el mapa como referencia para ese registro. Los mapas que están en la base se abren con sus áreas.
- La imagen de vista previa, en los **ajustes del mapa**, se convierte en el minimapa. El lobby muestra la imagen que se envía a BAR junto con el mapa, así que guárdala desde ahí.
- Los árboles, rocas y cristales del juego se ven como formas sencillas en el editor. Los modelos importados se ven tal como son.
- Antes de enviar un mapa, lee la [lista de control de BAR](https://www.beyondallreason.info/guide/map-checklist).
- **Jugadores de IA:** BARbarian no necesita nada especial en el mapa. Usa los puntos de metal que encuentra el juego, que son los que tú colocas, y empieza dentro de la zona de inicio de su equipo. Nada en su código evita la lava, así que puede meterse en ella.

## Sin abrir la ventana

```sh
bar-map-editor generate valley.sd7 --style valleys --size 12x12 --seed 7 --players 4 --name "Valley"
bar-map-editor check valley.sd7
bar-map-editor export valley.barmap valley.sd7
```

## Compilar el código

```sh
git clone https://github.com/jbrandelero/beyond-all-reason-map-editor
cd beyond-all-reason-map-editor
cargo run --release
```

Solo necesitas una versión actual de [Rust](https://rustup.rs).

`cargo test` comprueba la ida y vuelta de los formatos, el equilibrio de los mapas generados y las traducciones. El código está en `src`: `doc.rs` es el mapa, `terrain.rs` los pinceles y el generador, `bake.rs` la textura, `smf.rs` y `files.rs` los formatos, `render.rs` la vista 3D, y `app.rs`, `panels.rs` y `dialogs.rs` la interfaz.

### Añadir un idioma

Copia [`lang/es.json`](lang/es.json), traduce el lado derecho y guárdalo, por ejemplo, como `lang/de.json` en una carpeta `lang` junto al programa. Aparecerá en el menú de idiomas al volver a abrirlo. Se agradecen los pull requests con idiomas nuevos.

### Versiones

Cada push se prueba y se compila para Windows, Linux y macOS. Para publicar una versión, sube `version` en `Cargo.toml` y haz push a `main`. GitHub Actions hace el resto.

## Licencia

[GPL v2](LICENSE) o cualquier versión posterior. Las fuentes Barlow y B612 Mono usan la SIL Open Font License. Las áreas de inicio de los mapas de BAR vienen de [maps-metadata](https://github.com/beyond-all-reason/maps-metadata), bajo la Apache License 2.0.

Este es un proyecto independiente, sin relación con el equipo de Beyond All Reason. El formato de los mapas sigue el código del [motor Recoil](https://github.com/beyond-all-reason/RecoilEngine), y el flujo de trabajo sigue la [guía de mapas de BAR](https://www.beyondallreason.info/guide/mapmaking-resources).

Su hermano: [Rulesmith, el editor de modos de juego](https://github.com/jbrandelero/beyond-all-reason-setting-editor).

## Patrocinio

<a href="https://brandelero.co"><img src="docs/sponsor.png" height="48" alt="Brandelero Consulting"></a>

Patrocinado por [Brandelero](https://brandelero.co), desarrollo de software a medida.
