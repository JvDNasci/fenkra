# Script (`fenkra-roteiro`)

[Português](roteiro.md) · **English**

A sequence of Fenkra commands in JSON, with parameters, repetition and condition. It is data, not code: nothing is
interpreted besides arithmetic, and only commands touch files, always inside the project folder.

```bash
fenkra-cli --pasta projeto roteiro placa_furada.json colunas=5 --simular
fenkra-cli --pasta projeto roteiro placa_furada.json colunas=5 --saida placa.fkx
```

| Field | What it is |
|---|---|
| `formato`, `format_version` | `"fenkra-roteiro"` and `1` |
| `nome`, `descricao` | Free text |
| `parametros` | Name and default value, a number or an expression without other parameters |
| `passos` | List of steps |

## Steps

| Step | What it does |
|---|---|
| `{"comando": "extrudar", "args": {...}}` | A command of the [API](api-json.en.md) that changes the model, or `salvar`, `salvar_montagem`, `salvar_recurso` |
| `{"repetir": "n", "indice": "i", "passos": [...]}` | Repeats; `i` goes from 0 to n − 1 |
| `{"se": {"a": "i", "op": "<", "b": 3}, "entao": [...], "senao": [...]}` | Condition with `<`, `<=`, `>`, `>=`, `==` or `!=`; also accepts an expression, in which zero is false |
| `{"definir": {"x": "i * passo"}}` | Creates or changes variables. Expressions in the same step use the values from before it |

Any step accepts `nota`, a text for the reader.

In `args`, `${expression}` becomes the result. Alone in the text, it comes out as a number; in the middle, as text:
`"furo${i}"`. The expressions are the same as those of part parameters.

## Guarantees

- **All or nothing.** If a step fails, or if an item enters with an error, the part and the assembly go back to what they
  were. An already saved file stays, and the message says which.
- **One undo** removes the whole script.
- **Always terminates:** up to 2000 commands, 20 thousand repetitions, 8 levels and 1 MB of text.
