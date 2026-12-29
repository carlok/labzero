# LabZero mascot

The 3D robot of the project page. The page uses the built files in `site/mascot/`:
`labzero-mascot.js` (viewer with three.js inside), `labzero.glb` (model) and
`labzero-poster.webp` (picture shown until the model is there).

- `labzero.sculta`: the model, for [Sculta](https://github.com/wrong-nebula/sculta) (MIT)
- `pack.mjs`: makes the exported model smaller
- `labzero-mascot.src.js`: the viewer, with [three.js](https://threejs.org) (MIT)

## Walking

The robot's home is where the page puts it with `left: 0`. If the page gives the element
a larger `left`, the robot starts there, walks home, waves, and later takes short strolls
between the two places. With "reduce motion" the page should set `left: 0`.

When it is ready the element gets a `mascot` event. From then on: `element.mascot.wave()`,
`.play()` (hop and wave), `.walk(to)`, from 0 (home) to 1 (the starting place), and
`.rest(true)` to pause it.

## Moods

`element.mascot.mood(name)` changes its face and posture until the next call:

| Name | Eye | Body | On the project page |
|------|-----|------|---------------------|
| `think` | three dots | taps its head | LabZero is to move |
| `happy` | a smile | hops, both arms up | LabZero won |
| `even` | a line | holds a hand out: so-so | a draw |
| `sad` | half closed | hangs its head and arm | LabZero lost |
| none | a disc | waits, waves and strolls | the opponent is to move, or no game |

## Build

The viewer, with the exact versions in `package-lock.json`:

```bash
npm ci
npm run build
```

Before publishing the page, GitHub does the same and stops if the result differs from
`site/mascot/labzero-mascot.js`.

The model, only if it changes:

```bash
npx -y sculta-3d eval --strict --scene --out raw.glb labzero.sculta
npm i --no-save @gltf-transform/core @gltf-transform/extensions @gltf-transform/functions
node pack.mjs raw.glb ../../site/mascot/labzero.glb
```
