import {NodeIO} from '@gltf-transform/core';import {ALL_EXTENSIONS} from '@gltf-transform/extensions';import {weld,quantize,dedup,prune} from '@gltf-transform/functions';
const [,,i,o]=process.argv;const io=new NodeIO().registerExtensions(ALL_EXTENSIONS);const d=await io.read(i);
for(const x of [...d.getRoot().listNodes(),...d.getRoot().listMeshes(),...d.getRoot().listMaterials(),...d.getRoot().listScenes()])x.setExtras({});
for(const m of d.getRoot().listMeshes())for(const p of m.listPrimitives()){for(const t of ['TEXCOORD_0','TANGENT']){if(p.getAttribute(t))p.setAttribute(t,null)}}
await d.transform(weld(),dedup(),prune({keepAttributes:false}),quantize({quantizePosition:14,quantizeNormal:10}),prune({keepAttributes:false}));await io.write(o,d);
