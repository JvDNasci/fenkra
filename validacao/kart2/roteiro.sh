#!/usr/bin/env bash
# SPDX-License-Identifier: LGPL-2.1-or-later
# Kart, segunda rodada, etapa 1 (chassi rolante): peças, montagem e provas de movimento.
# uso: bash roteiro.sh OFICINA KART2 PASTA
#   OFICINA  oficina_aviao.exe (exemplo do crate fenkra-app)
#   KART2    kart2.exe (exemplo do crate fenkra-montagem)
#   PASTA    onde ficam o modelo e os relatórios (fora do git)
# As bibliotecas do kernel precisam estar no PATH.
set -euo pipefail
export PYTHONUTF8=1 PYTHONDONTWRITEBYTECODE=1
aqui=$(cd "$(dirname "$0")" && pwd)
oficina=$1; kart2=$2; pasta=$3
rot="$pasta/modelo/roteiro.json"
mkdir -p "$pasta/modelo"
python "$aqui/kart2.py" "$rot" | tee "$pasta/contas.log"
"$oficina" pecas "$pasta/modelo" "$rot" > "$pasta/pecas.log" 2>&1
tail -1 "$pasta/pecas.log"
grep -q '^peças com problema: 0$' "$pasta/pecas.log" || { grep -E '^(RUIM|FALHA)' "$pasta/pecas.log"; exit 1; }
"$kart2" pecas "$pasta/modelo" "$rot" | tee "$pasta/transmissao.log"
"$oficina" montar "$pasta/modelo" "$rot" > "$pasta/montar.log" 2>&1 || { tail -5 "$pasta/montar.log"; exit 1; }
grep -v '^{' "$pasta/montar.log"
"$kart2" fechar "$pasta/modelo" "$rot" | tee "$pasta/provas.log"
