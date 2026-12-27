# Roteiro (`fenkra-roteiro`)

**Português** · [English](roteiro.en.md)

Sequência de comandos do Fenkra em JSON, com parâmetros, repetição e condição. É dado, não código: nada é
interpretado além de contas, e só os comandos tocam em arquivo, sempre dentro da pasta do projeto.

```bash
fenkra-cli --pasta projeto roteiro placa_furada.json colunas=5 --simular
fenkra-cli --pasta projeto roteiro placa_furada.json colunas=5 --saida placa.fkx
```

| Campo | O que é |
|---|---|
| `formato`, `format_version` | `"fenkra-roteiro"` e `1` |
| `nome`, `descricao` | Texto livre |
| `parametros` | Nome e valor padrão, um número ou uma conta sem outros parâmetros |
| `passos` | Lista de passos |

## Passos

| Passo | O que faz |
|---|---|
| `{"comando": "extrudar", "args": {...}}` | Um comando da [API](api-json.md) que mude o modelo, ou `salvar`, `salvar_montagem`, `salvar_recurso` |
| `{"repetir": "n", "indice": "i", "passos": [...]}` | Repete; `i` vai de 0 a n − 1 |
| `{"se": {"a": "i", "op": "<", "b": 3}, "entao": [...], "senao": [...]}` | Condição com `<`, `<=`, `>`, `>=`, `==` ou `!=`; também aceita uma conta, em que zero é falso |
| `{"definir": {"x": "i * passo"}}` | Cria ou muda variáveis. As contas do mesmo passo usam os valores de antes dele |

Qualquer passo aceita `nota`, um texto para quem lê.

Em `args`, `${conta}` vira o resultado. Sozinho no texto, sai como número; no meio, como texto:
`"furo${i}"`. As contas são as mesmas dos parâmetros da peça.

## Garantias

- **Tudo ou nada.** Se um passo falha, ou se um item entra com erro, a peça e a montagem voltam ao que eram.
  Arquivo já gravado fica, e a mensagem diz qual.
- **Um desfazer** tira o roteiro inteiro.
- **Sempre termina:** até 2000 comandos, 20 mil repetições, 8 níveis e 1 MB de texto.
