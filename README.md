<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Cartograph

A map editor for [Beyond All Reason](https://www.beyondallreason.info), in one program.<br>Shape the ground, place metal and bases, test the routes, and export a finished `.sd7`.

[![Build](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml/badge.svg)](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/jbrandelero/beyond-all-reason-map-editor?color=ff8a3d)](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)
[![GPL v2+](https://img.shields.io/badge/license-GPL--2.0--or--later-4f9be0)](LICENSE)

**English** · [Português](README.pt-BR.md) · [Español](README.es.md)

<img src="docs/editor.png" alt="The editor with a generated valley map in 3D">

</div>

Making a BAR map usually takes several tools: one for the terrain, one for painting, one for compiling, and a text editor for the settings. Cartograph does all of it in one window, and the symmetry you choose applies to everything you do. It runs on Windows, Linux and macOS, in English and Spanish.

## Download

| | |
|---|---|
| **Windows** | `windows-x64.zip` |
| **Linux** | `linux-x64.tar.gz` |
| **macOS** | `macos-universal.zip` |

**[Get the latest version](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)**. Unpack it and start `bar-map-editor`. There is nothing to install. It needs OpenGL 3.3.

The programs are not signed. On Windows, choose **More info → Run anyway** the first time. On macOS, try to open the app once, then allow it under **System Settings → Privacy & Security**.

## Your first map

1. Press **New map**, pick a size and a landform, and press **Generate map**. You get terrain, bases, metal, vents, trees and grass, all balanced.
2. Change what you like. The left mouse button uses the tool, the right one turns the camera, and the wheel zooms.
3. Open **Pathing** and check that vehicles reach every base.
4. Press **Export .sd7**. The checklist shows what still needs work. If BAR is installed in its usual folder, **Install in BAR** puts the map straight into the game.

## Play it online

Skirmish takes any map in your folder, but online rooms only offer maps that the BAR team has added to the game. To get yours in:

1. Play a full match on it in Skirmish and go through the [map checklist](https://www.beyondallreason.info/guide/map-checklist).
2. Join the **[BAR Discord](https://discord.gg/beyond-all-reason)**, open the **#mapping** channel, create a thread for your map and attach the `.sd7`.
3. Ping **@mapper** in the thread and improve the map with the feedback.
4. When it is ready, ask for a formal review there and attach the final `.sd7`. Two reviewers must approve it. See [how the review works](https://www.beyondallreason.info/guide/map-reviews-process).

The editor shows these steps after each export, and under **Help → Publish your map in BAR**.

## What it does

| | |
|---|---|
| **Terrain** | Raise, lower, smooth, flatten, ramp, noise, terrace, erode, and stamps, including your own grey images. Six brush shapes, two of them drawn anew after every use |
| **Generate** | Valleys, islands, canyons, plateaus, craters or flat ground, with rain erosion. Passages are opened until every base is connected |
| **Texture** | Four layers that follow slope and height, plus hand painting. Your own colors, tiling pictures, or a finished texture. Paint how much the ground shines |
| **Metal** | Spots and geo vents, with the income of each one. Exposed metal is painted under every spot. Place by hand or spread them evenly |
| **Features** | Trees, rocks and crystals that ship with the game, plus broadleaf trees, birches, palms, ferns, alien plants and boulders made for the editor. Import your own `.glb`, `.gltf`, `.obj` or `.s3o` models, or reuse the ones in another map. See how much metal and energy each group gives when reclaimed, in the same fields the game draws. Put units and buildings on the map to judge its scale |
| **Starts** | Positions and start boxes for up to 16 teams. Boxes can be polygons, and each number of teams can have its own |
| **Types and grass** | Movement speed by ground type, and grass density |
| **Environment** | Sun, fog, wind, tide, water, lava and skybox, with six presets |
| **Pathing** | Where vehicles, bots and all-terrain units can go, and the shortest route between two points |

Mirror, rotation, four-corner and diagonal symmetry work in every mode. Everything can be undone, and an automatic copy protects unsaved work.

<table>
<tr>
<td width="50%"><img src="docs/features.png" alt="Features, with an imported tree"><br>Features, with an imported tree</td>
<td width="50%"><img src="docs/pathing.png" alt="Testing a route for vehicles"><br>Testing a route for vehicles</td>
</tr>
<tr>
<td><img src="docs/environment.png" alt="The lava preset"><br>The lava preset</td>
<td><img src="docs/about.png" alt="Version and links"><br>Version and links</td>
</tr>
</table>

## Files

| | Opens | Saves |
|---|:-:|:-:|
| `.barmap` project | ✓ | ✓ |
| `.sd7` map | ✓ | ✓ |
| `.smf` with its `.smt` | ✓ | |
| Heightmap, texture, metal, type and grass images | ✓ | ✓ |
| `.glb` `.gltf` `.obj` `.s3o` models | ✓ | |

You can also drop any of these onto the window. An exported map contains the `.smf` and `.smt`, normal, specular and splat maps, four detail textures, grass, start boxes, lava settings and `mapinfo.lua`.

## Shortcuts

| | |
|---|---|
| Right drag / middle drag / wheel | Turn / move / zoom |
| `WASD` | Move the camera |
| `Ctrl` + wheel, or `[` `]` | Brush radius |
| `Shift` + wheel | Brush strength |
| `1` to `0` | Modes, top to bottom |
| `V` | 3D or top view |
| `Alt` + click | Flatten: take the height under the pointer |
| `F1` | The full list |

## Good to know

- Exported maps were loaded in the Spring 106 engine, the ancestor of BAR's Recoil, and read back with BAR's own map converter. Play your map in BAR before you publish it.
- Opening an `.sd7` keeps its terrain, metal, features, models, starts and settings. A copy has the same ground texture, normal and specular maps as the original wherever you did not paint. Scripts, such as weather effects, are not carried over.
- BAR's lobby takes start boxes from its own map database. The boxes you draw travel in the map as a reference for that entry. Maps that are in the database open with their boxes.
- The preview image in **Map settings** becomes the minimap. The lobby shows the picture that is sent to BAR together with the map, so save it from there.
- The trees, rocks and crystals of the game appear as simple shapes in the editor. Imported models show their real look.
- Before you submit a map, read the [BAR map checklist](https://www.beyondallreason.info/guide/map-checklist).
- **AI players:** BARbarian needs nothing special from a map. It uses the metal spots the game finds, which are the ones you place, and starts inside its team's start box. Nothing in its code avoids lava, so it may walk into it.

## Without the window

```sh
bar-map-editor generate valley.sd7 --style valleys --size 12x12 --seed 7 --players 4 --name "Valley"
bar-map-editor check valley.sd7
bar-map-editor export valley.barmap valley.sd7
```

## Build from source

```sh
git clone https://github.com/jbrandelero/beyond-all-reason-map-editor
cd beyond-all-reason-map-editor
cargo run --release
```

You need a current [Rust](https://rustup.rs) and nothing else.

`cargo test` runs the format round trips, the fairness checks on generated maps, and the translation check. The code lives in `src`: `doc.rs` is the map, `terrain.rs` the brushes and generator, `bake.rs` the texture, `smf.rs` and `files.rs` the formats, `render.rs` the 3D view, and `app.rs`, `panels.rs` and `dialogs.rs` the interface.

### Add a language

Copy [`lang/es.json`](lang/es.json), translate the right-hand side, and save it as, say, `lang/de.json` in a folder named `lang` next to the program. It appears in the language menu on the next start. Pull requests with new languages are welcome.

### Releases

Every push is tested and built for Windows, Linux and macOS. To publish a release, raise `version` in `Cargo.toml` and push to `main`. GitHub Actions does the rest.

## License

[GPL v2](LICENSE) or any later version. The fonts Barlow and B612 Mono are under the SIL Open Font License. The start boxes of BAR's maps come from [maps-metadata](https://github.com/beyond-all-reason/maps-metadata), under the Apache License 2.0.

This is an independent project and is not affiliated with the Beyond All Reason team. The map format follows the [Recoil engine](https://github.com/beyond-all-reason/RecoilEngine) source, and the workflow follows the [BAR mapmaking guide](https://www.beyondallreason.info/guide/mapmaking-resources).

Its sibling: [Rulesmith, the game mode editor](https://github.com/jbrandelero/beyond-all-reason-setting-editor).

## Sponsor

<a href="https://brandelero.co"><img src="docs/sponsor.png" height="48" alt="Brandelero Consulting"></a>

Sponsored by [Brandelero](https://brandelero.co), custom software development.
