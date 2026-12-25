#!/usr/bin/env bash
# SPDX-License-Identifier: LGPL-2.1-or-later
# Prova do avião agrícola inteira: peças, montagem, interferências, medidas e fotos.
# uso: bash roteiro.sh PROGRAMA PASTA [etapas]
#   PROGRAMA  oficina_aviao.exe (exemplo do crate fenkra-app), com as bibliotecas do kernel no PATH
#   PASTA     onde ficam o modelo, os relatórios e as imagens (fora do git)
#   etapas    pecas,montar,conferir,medir,fotos (todas, se faltar)
set -euo pipefail
export PYTHONUTF8=1 PYTHONDONTWRITEBYTECODE=1
aqui=$(cd "$(dirname "$0")" && pwd)
prog=$1; pasta=$2; etapas=,${3:-pecas,montar,conferir,medir,fotos},
mkdir -p "$pasta/modelo" "$pasta/area" "$pasta/fotos"
faz() { [[ $etapas == *,$1,* ]]; }
rodar() { # saída inteira no relatório; para no primeiro erro
    local rel=$1; shift
    "$prog" "$@" > "$pasta/$rel" 2>&1 || { tail -20 "$pasta/$rel"; echo "FALHOU: $rel"; exit 1; }
}
python "$aqui/aviao.py" "$pasta/modelo/roteiro.json" > /dev/null
if faz pecas; then rodar pecas.log pecas "$pasta/modelo" "$pasta/modelo/roteiro.json"; tail -1 "$pasta/pecas.log"; fi
if faz montar; then rodar montar.log montar "$pasta/modelo" "$pasta/modelo/roteiro.json"; grep -v '^{' "$pasta/montar.log"; fi
if faz conferir; then rodar conferir.log conferir "$pasta/modelo" aviao.fka; echo "conferência pronta"; fi
if faz medir; then
    rodar area.log foto "$pasta/modelo" aviao.fka "$pasta/area" "$aqui/area.json"
    python "$aqui/confere.py" "$pasta/conferir.log" "$pasta/area/asa.png" "$pasta/area/fundo.png" | tee "$pasta/medidas.txt"
fi
if faz fotos; then rodar foto.log foto "$pasta/modelo" aviao.fka "$pasta/fotos" "$aqui/fotos.json"; cat "$pasta/foto.log"; fi
