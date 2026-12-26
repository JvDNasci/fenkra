# SPDX-License-Identifier: LGPL-2.1-or-later
"""Gera o instalador .msi do Fenkra a partir da pasta montada pelo release.ps1.

    py -3.12 scripts/instalador.py dist/Fenkra-<versão>-windows-x64 <versão> <saida.msi>

Usa só o msilib, que vem com o Python até a 3.12, e o próprio Windows Installer: nada a baixar.
Instala por usuário, sem pedir administrador, em %LOCALAPPDATA%\\Programs\\Fenkra. Três partes:
Programa (obrigatória), Atalhos e Documentos (abrir .fkp, .fka e .fkd com duplo clique).
"""
import ctypes
import os
import re
import sys
import tempfile
import uuid

import msilib
from msilib import schema, sequence

# Identifica o Fenkra em todas as versões: é o que faz a nova substituir a antiga. Nunca mude.
FAMILIA = "{7C0B8E52-4E0B-4B53-9B0E-6B7C6B1B4F0A}"
TIPOS = [("fkp", "Fenkra.Peca", "Peça do Fenkra"), ("fka", "Fenkra.Montagem", "Montagem do Fenkra"), ("fkd", "Fenkra.Desenho", "Desenho do Fenkra")]


def versao_msi(v):
    """0.1.0-alpha.45 -> 0.1.45: o Windows Installer só compara três números."""
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:-alpha\.(\d+))?", v)
    if not m:
        raise SystemExit(f"versão fora do esperado: {v}")
    if m[4]:
        return f"{m[1]}.{m[2]}.{m[4]}"
    # a versão final passa de qualquer alpha do mesmo número
    return f"{m[1]}.{m[2]}.{10000 + int(m[3])}"


def guid():
    return "{" + str(uuid.uuid4()).upper() + "}"


def acentos(arquivo):
    """Marca o banco como Windows-1252; sem isto os acentos saem trocados."""
    msi = ctypes.WinDLL("msi")
    h = ctypes.c_uint()
    with tempfile.TemporaryDirectory() as t:
        with open(os.path.join(t, "cp.idt"), "w", newline="") as f:
            f.write("\r\n\r\n1252\t_ForceCodepage\r\n")
        for r in (
            msi.MsiOpenDatabaseW(arquivo, ctypes.c_wchar_p(1), ctypes.byref(h)),
            msi.MsiDatabaseImportW(h, t, "cp.idt"),
            msi.MsiDatabaseCommit(h),
        ):
            if r:
                raise SystemExit(f"não consegui marcar os acentos do instalador (erro {r})")
        msi.MsiCloseHandle(h)


def telas(db):
    msilib.add_data(db, "TextStyle", [("Normal", "Segoe UI", 9, None, 0), ("Titulo", "Segoe UI", 15, None, 0)])
    msilib.add_data(db, "Property", [("DefaultUIFont", "Normal"), ("ABRIR", "1")])
    msilib.add_data(db, "UIText", [("bytes", "bytes"), ("KB", "KB"), ("MB", "MB"), ("GB", "GB")])
    msilib.add_data(db, "ActionText", [
        ("InstallFiles", "Copiando os arquivos", None),
        ("CreateShortcuts", "Criando os atalhos", None),
        ("WriteRegistryValues", "Ligando os arquivos do Fenkra ao programa", None),
        ("RemoveFiles", "Removendo os arquivos", None),
        ("RemoveExistingProducts", "Tirando a versão anterior", None),
    ])
    L, A = 370, 230

    def tela(nome, titulo, texto, primeiro, atributos=3):
        d = msilib.Dialog(db, nome, 50, 50, L, A, atributos, "Fenkra CAD [VERSAO]", primeiro, primeiro, primeiro)
        d.text("Titulo", 20, 18, L - 40, 24, 0x30003, "{\\Titulo}" + titulo)
        d.text("Texto", 20, 52, L - 40, 96, 0x30003, texto)
        d.line("Linha", 0, A - 42, L, 0)
        return d

    d = tela("Inicio", "Instalar o Fenkra", "O Fenkra será instalado só para o seu usuário, sem pedir senha de administrador.\r\n\r\nPasta: [FENKRA]\r\n\r\nVersão alfa: guarde cópia dos seus projetos. Licença LGPL-2.1, com o texto dentro da pasta.", "Instalar")
    c = d.pushbutton("Instalar", L - 150, A - 30, 60, 18, 3, "Instalar", "Cancelar")
    c.event("EndDialog", "Return")
    d.pushbutton("Cancelar", L - 80, A - 30, 60, 18, 3, "Cancelar", "Instalar").event("EndDialog", "Exit")

    d = tela("Manter", "O Fenkra já está instalado", "Reparar copia os arquivos de novo. Remover tira o programa; seus projetos e configurações ficam.", "Reparar")
    c = d.pushbutton("Reparar", L - 220, A - 30, 60, 18, 3, "Reparar", "Remover")
    c.event("Reinstall", "ALL", "1", 1)
    c.event("EndDialog", "Return", "1", 2)
    c = d.pushbutton("Remover", L - 150, A - 30, 60, 18, 3, "Remover", "Cancelar")
    c.event("Remove", "ALL", "1", 1)
    c.event("EndDialog", "Return", "1", 2)
    d.pushbutton("Cancelar", L - 80, A - 30, 60, 18, 3, "Cancelar", "Reparar").event("EndDialog", "Exit")

    d = tela("Andamento", "Um instante", "Isto leva menos de um minuto.", "Cancelar", 1)
    d.text("Acao", 20, 150, L - 40, 12, 3, "").mapping("ActionText", "Text")
    d.control("Barra", "ProgressBar", 20, 165, L - 40, 10, 65537, None, None, None, None).mapping("SetProgress", "Progress")
    d.pushbutton("Cancelar", L - 80, A - 30, 60, 18, 3, "Cancelar", None).event("EndDialog", "Exit")

    d = tela("Pronto", "Pronto", "O Fenkra está no menu Iniciar.\r\n\r\nPara usar com uma IA, abra \"Fenkra - ligar a IA\" no menu Iniciar: ele mostra o texto a colar no seu programa de IA.", "Fechar")
    d.checkbox("Abrir", 20, 160, 200, 14, 3, "ABRIR", "Abrir o Fenkra agora", "Fechar").condition("Hide", 'Installed OR REMOVE="ALL"')
    c = d.pushbutton("Fechar", L - 80, A - 30, 60, 18, 3, "Fechar", "Abrir")
    c.event("DoAction", "AbrirFenkra", 'ABRIR="1" AND NOT Installed', 1)
    c.event("EndDialog", "Return", "1", 2)

    for nome, titulo, texto in [
        ("Falhou", "Não deu certo", "A instalação parou antes do fim e nada ficou pela metade. Feche o Fenkra, se estiver aberto, e tente de novo."),
        ("Parou", "Instalação cancelada", "Nada foi mudado no computador."),
    ]:
        tela(nome, titulo, texto, "Fechar").pushbutton("Fechar", L - 80, A - 30, 60, 18, 3, "Fechar", None).event("EndDialog", "Exit")

    # pedidos do próprio Windows Installer: cancelar, erro e arquivo em uso
    d = msilib.Dialog(db, "ErrorDlg", 50, 50, 330, 101, 65543, "Fenkra CAD", "ErrorText", None, None)
    d.text("ErrorText", 20, 9, 290, 48, 0x30003, "")
    for i, (n, t, ev) in enumerate([("N", "Não", "ErrorNo"), ("Y", "Sim", "ErrorYes"), ("A", "Parar", "ErrorAbort"), ("C", "Cancelar", "ErrorCancel"), ("I", "Ignorar", "ErrorIgnore"), ("O", "OK", "ErrorOk"), ("R", "Repetir", "ErrorRetry")]):
        d.pushbutton(n, 120, 72, 60, 18, 3, t, None).event("EndDialog", ev)
    msilib.add_data(db, "Property", [("ErrorDialog", "ErrorDlg")])

    msilib.add_data(db, "InstallUISequence", [
        ("Inicio", "NOT Installed", 1230),
        ("Manter", "Installed", 1240),
        ("Andamento", None, 1280),
        ("Pronto", None, -1),
        ("Parou", None, -2),
        ("Falhou", None, -3),
    ])


def gerar(pasta, versao, saida):
    pasta, saida = os.path.abspath(pasta), os.path.abspath(saida)
    if not os.path.isfile(os.path.join(pasta, "fenkra.exe")):
        raise SystemExit(f"não achei fenkra.exe em {pasta}")
    numero = versao_msi(versao)
    db = msilib.init_database(saida, schema, "Fenkra CAD", guid(), numero, "Fenkra")
    db.Close()
    acentos(saida)
    db = msilib.OpenDatabase(saida, msilib.MSIDBOPEN_TRANSACT)

    si = db.GetSummaryInformation(20)
    si.SetProperty(msilib.PID_CODEPAGE, 1252)
    si.SetProperty(msilib.PID_TITLE, f"Fenkra CAD {versao}")
    si.SetProperty(msilib.PID_TEMPLATE, "x64;1046")
    si.SetProperty(msilib.PID_WORDCOUNT, 2 | 8)  # comprimido; 8 = não pede administrador
    si.SetProperty(msilib.PID_PAGECOUNT, 500)
    si.Persist()

    # RemoveExistingProducts antes de copiar: a versão velha sai inteira
    seq = [(a, c, 1450 if a == "RemoveExistingProducts" else n) for a, c, n in sequence.InstallExecuteSequence]
    msilib.add_data(db, "InstallExecuteSequence", seq)
    msilib.add_data(db, "InstallUISequence", [("FindRelatedProducts", None, 200), ("CostInitialize", None, 800), ("FileCost", None, 900), ("CostFinalize", None, 1000), ("ExecuteAction", None, 1300)])
    msilib.add_data(db, "AdminExecuteSequence", sequence.AdminExecuteSequence)
    msilib.add_data(db, "Property", [
        ("UpgradeCode", FAMILIA),
        ("VERSAO", versao),
        # copia todo arquivo, mesmo igual ao que já está lá: a versão velha sai logo depois da conta
        ("REINSTALLMODE", "amus"),
        ("SecureCustomProperties", "VERSAOANTIGA;VERSAONOVA"),
        ("ARPPRODUCTICON", "fenkra.ico"),
        ("ARPURLINFOABOUT", "https://github.com/jvdnasci/fenkra"),
        ("ARPNOMODIFY", "1"),
    ])
    msilib.add_data(db, "Upgrade", [
        (FAMILIA, None, numero, None, 256 | 512, None, "VERSAOANTIGA"),
    ])
    raiz = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    msilib.add_data(db, "Icon", [("fenkra.ico", msilib.Binary(os.path.join(raiz, "assets", "app", "fenix.ico")))])

    programa = msilib.Feature(db, "Programa", "Fenkra CAD", "O programa e as bibliotecas.", 1, directory="FENKRA")
    atalhos = msilib.Feature(db, "Atalhos", "Atalhos", "Menu Iniciar e área de trabalho.", 2)
    documentos = msilib.Feature(db, "Documentos", "Arquivos do Fenkra", "Abrir .fkp, .fka e .fkd com duplo clique.", 3)

    cab = msilib.CAB("fenkra")
    alvo = msilib.Directory(db, cab, None, pasta, "TARGETDIR", "SourceDir")
    local = msilib.Directory(db, cab, alvo, ".", "LocalAppDataFolder", ".")
    programas = msilib.Directory(db, cab, local, ".", "PROGRAMAS", "Programs")
    fenkra = msilib.Directory(db, cab, programas, ".", "FENKRA", "Fenkra", 0)
    menu = msilib.Directory(db, cab, alvo, ".", "ProgramMenuFolder", ".")
    mesa = msilib.Directory(db, cab, alvo, ".", "DesktopFolder", ".")

    programa.set_current()

    def copiar(d):
        nomes = sorted(os.listdir(d.absolute))
        arquivos = [n for n in nomes if os.path.isfile(os.path.join(d.absolute, n))]
        if arquivos:
            d.start_component(feature=programa, flags=0, keyfile="fenkra.exe" if "fenkra.exe" in arquivos else arquivos[0])
            for n in arquivos:
                d.add_file(n)
        for n in nomes:
            if os.path.isdir(os.path.join(d.absolute, n)) and n != "__pycache__":
                copiar(msilib.Directory(db, cab, d, n, n, f"{d.make_short(n)}|{n}", 0))

    copiar(fenkra)

    def marca(comp, d, feature, linhas):
        """Componente sem arquivo: quem o identifica é uma chave do usuário."""
        chave = "reg_" + comp
        msilib.add_data(db, "Component", [(comp, guid(), d.logical, 4 | 256, None, chave)])
        msilib.add_data(db, "FeatureComponents", [(feature.id, comp)])
        msilib.add_data(db, "Registry", [(chave, 1, r"Software\Fenkra\Instalador", comp, "#1", comp)])
        msilib.add_data(db, "Registry", [(f"{comp}_{i}", 1, k, n, v, comp) for i, (k, n, v) in enumerate(linhas)])

    marca("Atalho", menu, atalhos, [])
    marca("Mesa", mesa, atalhos, [])
    msilib.add_data(db, "Shortcut", [
        ("MenuFenkra", menu.logical, "FENKRA|Fenkra CAD", "Atalho", "[FENKRA]fenkra.exe", None, "CAD 3D paramétrico", None, "fenkra.ico", 0, 1, "FENKRA"),
        ("MenuIA", menu.logical, "FENKRAIA|Fenkra - ligar a IA", "Atalho", "[SystemFolder]cmd.exe", '/k ""[FENKRA]fenkra-mcp.exe" --configuracao"', "Mostra o texto a colar no seu programa de IA", None, "fenkra.ico", 0, 1, "FENKRA"),
        ("MesaFenkra", mesa.logical, "FENKRA|Fenkra CAD", "Mesa", "[FENKRA]fenkra.exe", None, "CAD 3D paramétrico", None, "fenkra.ico", 0, 1, "FENKRA"),
    ])
    linhas = []
    for ext, classe, descricao in TIPOS:
        linhas += [
            (rf"Software\Classes\.{ext}", None, classe),
            (rf"Software\Classes\{classe}", None, descricao),
            (rf"Software\Classes\{classe}\shell\open\command", None, '"[FENKRA]fenkra.exe" "%1"'),
        ]
    marca("Abrir", fenkra, documentos, linhas)

    msilib.add_data(db, "CustomAction", [("AbrirFenkra", 34 | 192, "FENKRA", '"[FENKRA]fenkra.exe"')])
    telas(db)
    # versão mais nova já instalada: a tabela Upgrade avisa e a instalação para com a explicação
    msilib.add_data(db, "Upgrade", [(FAMILIA, numero, None, None, 2, None, "VERSAONOVA")])
    msilib.add_data(db, "CustomAction", [("JaTemNova", 19, None, "Este computador já tem uma versão mais nova do Fenkra. Remova-a antes de instalar esta.")])
    msilib.add_data(db, "InstallExecuteSequence", [("JaTemNova", "VERSAONOVA AND NOT Installed", 210)])
    msilib.add_data(db, "InstallUISequence", [("JaTemNova", "VERSAONOVA AND NOT Installed", 210)])
    db.Commit()
    cab.commit(db)
    db.Close()
    print(f"{saida}  {os.path.getsize(saida) / 2**20:.1f} MB  {cab.index} arquivos")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    gerar(*sys.argv[1:])
