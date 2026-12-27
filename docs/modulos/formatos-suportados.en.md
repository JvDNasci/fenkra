# Supported formats

[Português](formatos-suportados.md) · **English**

> The Portuguese original is generated from `Registro::matriz`; this translation is kept by hand, so check the
> [Portuguese table](formatos-suportados.en.md) if they differ. Each cell is checked by writing and reading a test model
> in `crates/fenkra-conversor/tests/matriz.rs`. To regenerate the original:
> `FENKRA_ATUALIZAR_MATRIZ=1 cargo test -p fenkra-conversor --test matriz`.

| Format | Extensions | Read | Write | Exact geometry | Mesh | Color | Layers | Assembly | PMI | Parameters | Unit | Provider |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| STEP | step, stp | yes | yes | yes | – | yes | yes | yes | yes | – | yes | OpenCASCADE |
| IGES | igs, iges | yes | yes | yes | – | yes | – | – | – | – | yes | OpenCASCADE |
| BREP | brep | yes | yes | yes | – | – | – | – | – | – | – | OpenCASCADE |
| 3DM | 3dm | yes | yes | yes | – | yes | yes | – | – | – | yes | openNURBS |
| DXF | dxf | yes | yes | yes | – | – | yes | – | – | – | yes | Fenkra |
| SVG | svg | yes | yes | yes | – | – | yes | – | – | – | yes | Fenkra |
| DWG | dwg | yes | yes | yes | – | – | yes | – | – | – | yes | acadrust (native) or LibreDWG (external) |
| PLT | plt, hpgl | yes | yes | yes | – | – | – | – | – | – | yes | Fenkra |
| IFC | ifc | yes | yes | – | yes | yes | – | – | – | – | yes | Fenkra |
| Parametric tree | fkx | yes | yes | – | – | yes | – | yes | – | yes | yes | Fenkra |
| STL | stl | yes | yes | – | yes | – | – | – | – | – | – | Fenkra |
| OBJ | obj | yes | yes | – | yes | yes | – | – | – | – | – | Fenkra |
| PLY | ply | yes | yes | – | yes | yes | – | – | – | – | – | Fenkra |
| 3MF | 3mf | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| AMF | amf | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| glTF | gltf | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| GLB | glb | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| VRML | wrl, vrml | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| X3D | x3d | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| Collada | dae | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| USD | usda, usd | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| USDZ | usdz | yes | yes | – | yes | yes | – | yes | – | – | yes | Fenkra |
| FBX | fbx | yes | – | – | yes | yes | – | yes | – | – | yes | Fenkra |
| OFF | off | yes | yes | – | yes | yes | – | – | – | – | – | Fenkra |
| 3DS | 3ds | yes | yes | – | yes | yes | – | – | – | – | – | Fenkra |
| IDF | emn, idb, bdf, idf | yes | – | yes | – | – | – | yes | – | – | yes | Fenkra |
| IDX | idx | yes | – | yes | – | – | – | yes | – | – | yes | Fenkra |
