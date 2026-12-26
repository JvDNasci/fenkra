# SPDX-License-Identifier: LGPL-2.1-or-later
"""Cena do Fenkra para o Blender: monta materiais, luzes, câmera e chão e renderiza no Cycles.

Arquivo gerado pelo Fenkra. Uso, na pasta onde ele está:

    blender --background --factory-startup --python render_cena.py

Opções depois de `--`: `--so-montar` grava `cena.blend` e não renderiza; `--processador` não usa a placa
de vídeo; `--amostras N` troca a qualidade. Quadro de filme que já está na pasta não é refeito.
Unidades: metro, Z para cima.
"""

import json
import math
import os
import sys
import threading

import bpy
from mathutils import Matrix, Vector

CENA = json.loads(r"""__CENA__""")
PASTA = os.path.dirname(os.path.abspath(__file__))
OPCOES = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []


def vigiar():
    """Aberto pelo Fenkra: se o Fenkra fechar, a entrada padrão acaba e o Blender encerra junto."""
    while sys.stdin.buffer.read(1):
        pass
    os._exit(4)


VIGIADO = os.environ.get("FENKRA_VIGIA") == "1"
if VIGIADO:
    threading.Thread(target=vigiar, daemon=True).start()


def caminho(nome):
    return os.path.join(PASTA, nome)


def diga(*partes):
    # linhas com este começo são lidas pelo Fenkra para mostrar o andamento
    print("FENKRA", *partes, flush=True)


def matriz(m):
    return Matrix((m[0:4], m[4:8], m[8:12], (0.0, 0.0, 0.0, 1.0)))


def entrada(no, *nomes):
    """Entrada de um nó; o nome mudou entre versões do Blender."""
    for n in nomes:
        if n in no.inputs:
            return no.inputs[n]
    return None


def importar():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=caminho(CENA["glb"]))
    objetos = {}
    for o in list(bpy.data.objects):
        if o.type in {"LIGHT", "CAMERA"}:
            # as do GLB são aproximadas; as exatas são criadas abaixo
            bpy.data.objects.remove(o, do_unlink=True)
        elif "fenkra_objeto" in o:
            objetos[int(o["fenkra_objeto"])] = o
    return objetos


def vidro_claro(m):
    """A luz atravessa o vidro também na sombra, com a cor dele, para o interior aparecer."""
    if not m.use_nodes:
        return
    nos, liga = m.node_tree.nodes, m.node_tree.links
    p = next((n for n in nos if n.type == "BSDF_PRINCIPLED"), None)
    s = next((n for n in nos if n.type == "OUTPUT_MATERIAL"), None)
    t = entrada(p, "Transmission Weight", "Transmission") if p else None
    if not s or not t or t.default_value < 0.01:
        return
    cor = [max(c, 0.0) ** 0.5 for c in entrada(p, "Base Color").default_value[:3]]
    luz, conta = nos.new("ShaderNodeLightPath"), nos.new("ShaderNodeMath")
    conta.operation = "MULTIPLY"
    conta.inputs[1].default_value = t.default_value
    passa, mistura = nos.new("ShaderNodeBsdfTransparent"), nos.new("ShaderNodeMixShader")
    passa.inputs["Color"].default_value = (*cor, 1.0)
    liga.new(luz.outputs["Is Shadow Ray"], conta.inputs[0])
    liga.new(conta.outputs[0], mistura.inputs[0])
    liga.new(p.outputs[0], mistura.inputs[1])
    liga.new(passa.outputs[0], mistura.inputs[2])
    liga.new(mistura.outputs[0], s.inputs["Surface"])


def luzes():
    for i, l in enumerate(CENA["luzes"]):
        tipo = {"ponto": "POINT", "foco": "SPOT", "area": "AREA", "sol": "SUN"}[l["tipo"]]
        d = bpy.data.lights.new("Luz %d" % (i + 1), tipo)
        d.color = l["cor"]
        d.energy = l["potencia"]
        frente = Vector(l["direcao"])
        if tipo == "SUN":
            d.angle = 2.0 * l["meio_angulo"]
        elif tipo == "AREA":
            d.shape = "RECTANGLE"
            d.size, d.size_y = 2.0 * Vector(l["u"]).length, 2.0 * Vector(l["v"]).length
        else:
            d.shadow_soft_size = l["raio"]
        if tipo == "SPOT":
            d.spot_size = 2.0 * l["abertura"]
            d.spot_blend = l["borda"]
        o = bpy.data.objects.new(d.name, d)
        if tipo == "AREA":
            x, y = Vector(l["u"]).normalized(), Vector(l["v"]).normalized()
            giro = Matrix((x, y, -frente)).transposed()
            if giro.determinant() < 0.0:
                giro = Matrix((-x, y, -frente)).transposed()
        else:
            giro = frente.to_track_quat("-Z", "Y").to_matrix()
        o.matrix_world = Matrix.Translation(l["pos"]) @ giro.to_4x4()
        o.visible_camera = False
        bpy.context.scene.collection.objects.link(o)


def ambiente(cena):
    w = bpy.data.worlds.new("Ambiente")
    cena.world = w
    w.use_nodes = True
    nos, liga = w.node_tree.nodes, w.node_tree.links
    fundo = next(n for n in nos if n.type == "BACKGROUND")
    im = nos.new("ShaderNodeTexEnvironment")
    im.image = bpy.data.images.load(caminho(CENA["ambiente"]))
    liga.new(im.outputs["Color"], fundo.inputs["Color"])


def chao(cena):
    p = CENA["piso"]
    if p["tipo"] == "nenhum":
        return
    a, z = p["lado"], p["z"]
    m = bpy.data.meshes.new("Chão")
    cx, cy = p["centro"]
    m.from_pydata([(cx - a, cy - a, z), (cx + a, cy - a, z), (cx + a, cy + a, z), (cx - a, cy + a, z)], [], [(0, 1, 2, 3)])
    o = bpy.data.objects.new("Chão", m)
    cena.collection.objects.link(o)
    if p["tipo"] == "sombra":
        o.is_shadow_catcher = True
        return
    mat = bpy.data.materials.new("Piso")
    mat.use_nodes = True
    n = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    entrada(n, "Base Color").default_value = (*p["cor"], 1.0)
    entrada(n, "Roughness").default_value = p["rugosidade"]
    m.materials.append(mat)


def por_camera(o, c):
    d = o.data
    d.sensor_fit, d.sensor_height = "VERTICAL", 24.0
    d.type = "ORTHO" if c["orto"] else "PERSP"
    if c["orto"]:
        d.ortho_scale = 2.0 * c["meia_altura"]
    else:
        d.lens = 12.0 / c["meia_altura"]
        d.shift_y = c["desvio"] / 2.0
    d.clip_start, d.clip_end = c["perto"], c["longe"]
    d.dof.use_dof = c["lente"] > 0.0
    if d.dof.use_dof:
        d.dof.focus_distance = c["foco"]
        d.dof.aperture_fstop = d.lens / 1000.0 / (2.0 * c["lente"])
    o.matrix_world = matriz(c["matriz"])


def aparelho(cena):
    """Placa de vídeo quando o Cycles reconhece uma; senão, processador."""
    cena.cycles.device = "CPU"
    if "--processador" in OPCOES or not CENA["usar_placa"]:
        return "CPU"
    pref = bpy.context.preferences.addons["cycles"].preferences
    for tipo in ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI"):
        try:
            pref.compute_device_type = tipo
            pref.get_devices()
        except Exception:
            continue
        placas = [d for d in pref.devices if d.type == tipo]
        if placas:
            for d in pref.devices:
                d.use = d.type == tipo
            cena.cycles.device = "GPU"
            return "%s: %s" % (tipo, placas[0].name)
    return "CPU"


def preparar(cena):
    r, c = cena.render, cena.cycles
    r.engine = "CYCLES"
    r.resolution_x, r.resolution_y, r.resolution_percentage = CENA["largura"], CENA["altura"], 100
    r.use_persistent_data = len(CENA["quadros"]) > 0
    r.film_transparent = CENA["fundo"]["tipo"] != "ambiente"
    r.image_settings.file_format = "PNG"
    r.image_settings.color_mode = "RGBA"
    r.image_settings.color_depth = "8"
    c.samples = CENA["amostras"]
    if "--amostras" in OPCOES:
        c.samples = max(1, int(OPCOES[OPCOES.index("--amostras") + 1]))
    n = CENA["rebatidas"]
    c.max_bounces, c.diffuse_bounces, c.glossy_bounces = n + 12, n, n
    c.transmission_bounces, c.transparent_max_bounces = 12, 16
    c.caustics_refractive = False
    c.seed = 1
    c.use_denoising = CENA["reducao_ruido"]
    vista = cena.view_settings
    for nome in {"Filme": ("AgX", "Filmic"), "Suave": ("Filmic", "AgX")}.get(CENA["tom"], ()) + ("Standard",):
        try:
            vista.view_transform = nome
            break
        except TypeError:
            continue
    vista.exposure = CENA["exposicao"]


def por_fundo(arquivo):
    """Degradê atrás da peça, na cor de tela pedida: exposição e tom não o alteram."""
    f = CENA["fundo"]
    if f["tipo"] != "degrade":
        return
    import numpy as np

    im = bpy.data.images.load(arquivo)
    l, a = im.size
    p = np.empty(l * a * 4, dtype=np.float32)
    im.pixels.foreach_get(p)
    p = p.reshape(a, l, 4)
    y = 1.0 - np.arange(a, dtype=np.float32) / max(a - 1, 1)
    baixo, cima = np.array(f["baixo"], np.float32), np.array(f["cima"], np.float32)
    cor = cima + (baixo - cima) * y[:, None]
    alfa = p[..., 3:4]
    p[..., :3] = p[..., :3] * alfa + cor[:, None, :] * (1.0 - alfa)
    # ruído de meio nível desfaz as faixas do degradê
    p[..., :3] += (np.random.default_rng(3).random(p[..., :3].shape, dtype=np.float32) - 0.5) / 255.0
    p[..., 3] = 1.0
    im.pixels.foreach_set(np.clip(p, 0.0, 1.0).ravel())
    im.filepath_raw, im.file_format = arquivo, "PNG"
    im.save()
    bpy.data.images.remove(im)


def fotografar(cena, nome):
    final = caminho(nome)
    provisorio = final[: -len(".png")] + ".parcial.png"
    cena.render.filepath = provisorio
    bpy.ops.render.render(write_still=True)
    por_fundo(provisorio)
    # só o arquivo inteiro ganha o nome final
    os.replace(provisorio, final)


def principal():
    objetos = importar()
    cena = bpy.context.scene
    bases = {i: matriz(m) for i, m in enumerate(CENA["objetos"])}
    faltam = [i for i in bases if i not in objetos]
    if faltam:
        raise RuntimeError("objetos ausentes no GLB: %s" % faltam)
    for m in bpy.data.materials:
        vidro_claro(m)
    preparar(cena)
    luzes()
    ambiente(cena)
    chao(cena)
    o = bpy.data.objects.new("Câmera", bpy.data.cameras.new("Câmera"))
    cena.collection.objects.link(o)
    cena.camera = o

    def por_quadro(q):
        por_camera(o, q["camera"])
        mov = {i: matriz(m) for i, m in q["movimentos"]}
        for i, base in bases.items():
            objetos[i].matrix_world = mov[i] @ base if i in mov else base

    por_quadro({"camera": CENA["camera"], "movimentos": []})
    diga("aparelho", aparelho(cena))
    if "--so-montar" in OPCOES:
        bpy.ops.wm.save_as_mainfile(filepath=caminho("cena.blend"))
        return
    quadros = CENA["quadros"]
    if not quadros:
        diga("quadro", 0, 1)
        fotografar(cena, CENA["saida"])
        diga("quadro", 1, 1)
        return
    for i, q in enumerate(quadros):
        diga("quadro", i, len(quadros))
        nome = "quadro_%05d.png" % (i + 1)
        if not os.path.exists(caminho(nome)):
            por_quadro(q)
            fotografar(cena, nome)
    diga("quadro", len(quadros), len(quadros))


def encerrar(codigo):
    # com a vigia parada na leitura, o fim normal do Blender falha; aqui tudo já está gravado
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(codigo)


try:
    principal()
except Exception as e:
    diga("erro", e)
    if VIGIADO:
        import traceback

        traceback.print_exc()
        encerrar(3)
    raise
if VIGIADO:
    encerrar(0)
