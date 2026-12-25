# Workshop Jigs for SolidCraft

![Workshop Jigs overview](images/workshop-card.png)

Precision woodworking and shop jigs in clean-room Rust/WebAssembly: 2/4-corner router radius templates, 90° and angled drill/dowel guides, System 32 & 96 mm MFT hole-grid templates, 20 mm bench dogs, 90° clamping squares, and drilling templates made from the holes of an existing part.

**Requires SolidCraft 0.68.0 or newer.** If the install fails, update SolidCraft first.

## Install

1. **SolidCraft Workshop:** Open [Workshop Jigs on SolidCraft Workshop](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs) and click **Open in SolidCraft**.
2. **Or Install from URL:** In SolidCraft choose **Preferences › Plugins › Install from URL…** and enter:
   ```text
   Hainlein4711/solidcraft-workshop-jigs
   ```

The plugin requests no folder access, no command groups, and no network permissions.

## Tools

All six tools are in the **Workshop Jigs** drop-down.

| Tool | In the Workshop Jigs drop-down | Description |
|---|---|---|
| `router-radius-jig` | **Router Corner Radius Jig** | 2- or 4-corner router template with selectable radii (`3–60 mm`), alignment fences, and optional guide-bushing offset. |
| `drill-guide-block` | **Drill & Dowel Guide Block** | Single or inline row drill guide (`15°–90°`), with single edge fence or self-centering U-channel. Fence and channel sit on the side that faces the workpiece; an angled bore leaves the block exactly there, in the middle of the channel. |
| `system32-mft-jig` | **System 32 / MFT 96 mm Grid Jig** | System 32 shelf-pin jig (32 mm pitch, 37 mm inset measured from the inner face of the fence, where the panel edge rests) or MFT 96 mm template (20 mm direct or 30 mm copy-ring bores). |
| `mft-bench-dog` | **20 mm MFT Bench Dog** | Support-free 20 mm bench dog (`low-profile`, `flat-stop`, or `tall-peg`) with optional M8 through-hole. |
| `clamping-square` | **90° Clamping Square** | L-shaped 90° glue-up square with inside glue-relief notch and F-clamp pass-through slots. |
| `drilling-template` | **Drilling Template from Part** | Flat template with a mark for every hole that opens square on the picked face of your part. |

### Drilling Template from Part

![Drilling template with drill guides beside the part it was made from](images/drilling-template.png)

Print the template, hold it against the wall, mark the holes, drill.

1. Pick the flat face of your part that will touch the wall.
2. Choose what the template's holes are for: a pencil or punch (3 mm), guiding the wall drill, or the same size as in the part.
3. Click **Create Template**. The template appears beside the part, which stays as it is.

- **Which side goes where:** the arrow is sunk into the front. It faces you and points up, so the pattern cannot end up mirrored. The plate's top edge is straight for a spirit level, and the four notches show the middle of the hole pattern.
- **Which way is up:** *Automatic* takes Z, or Y for a part lying flat. Choose another direction under *Up on the wall* if your part is modelled differently.
- **Slots** get one mark in the middle, or one at each end.
- **Keyholes** are marked at the narrow end, where the screw sits. A keyhole whose narrow end is not round is refused with a message.
- **Leave out holes** you do not screw through, such as a cable opening, with *Smallest hole* and *Largest hole*.
- **Mesh bodies**, such as an imported STL, have no exact holes and are refused.

## In SolidCraft

![Workshop Jigs in SolidCraft](images/in-app.png)

## Previews

| Router Radius Jig | Self-Centering Drill Guide | System 32 Shelf-Pin Jig |
|---|---|---|
| ![4-corner router radius jig](images/router-radius-jig.png) | ![Self-centering drill guide block](images/drill-guide-block.png) | ![System 32 shelf-pin jig](images/system32-jig.png) |

| MFT 96 mm Grid Jig | 20 mm MFT Bench Dog | 90° Clamping Square |
|---|---|---|
| ![MFT 96 mm drilling template](images/mft-96-jig.png) | ![20 mm bench dog with M8 bore](images/mft-bench-dog.png) | ![90 degree clamping square](images/clamping-square.png) |

## Build & Test

```sh
./build.sh
```

## Works well with

- **[Vac Adapter](https://workshop.solidcraft.io/plugin/hainlein/vac-adapter)** — Custom dust-extraction couplers, reducers, and blast gates for shop tools.
- **[Joinery](https://workshop.solidcraft.io/plugin/hainlein/joinery)** — Box joints, dovetails, dowels, and cut lists for woodworking assemblies.
- **[Wall Mounts](https://workshop.solidcraft.io/plugin/hainlein/wall-mounts)** — French cleats, SKÅDIS, and pegboard mounts for organizing your shop.

## Feedback

Leave a comment on the [SolidCraft Workshop page](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs) or open an issue on [GitHub Issues](https://github.com/Hainlein4711/solidcraft-workshop-jigs/issues). Every comment is read and answered.

## Support

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B.svg?logo=ko-fi&logoColor=white)](https://ko-fi.com/hainlein) [![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00.svg?logo=buy-me-a-coffee&logoColor=black)](https://www.buymeacoffee.com/spookyger0)

Workshop Jigs is free and open-source (`MIT OR Apache-2.0`).

## Licence

MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
