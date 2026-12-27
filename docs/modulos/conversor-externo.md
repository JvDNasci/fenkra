# Conversor externo

**Português** · [English](conversor-externo.en.md)

O Fenkra lê formatos públicos. Formato fechado ele não decifra. Se você tem instalado um programa que converte esse
formato, o Fenkra pode chamá-lo e importar o resultado.

## Como cadastrar

1. Abra a tela **Formatos suportados** e veja a pasta em **Conversores externos**. No Windows ela é
   `%APPDATA%/Fenkra/conversores`; a variável `FENKRA_CONVERSORES` troca a pasta.
2. Crie nela um arquivo `.json` por conversor:

```json
{
  "nome": "Meu conversor",
  "programa": "C:/Programas/conversor.exe",
  "argumentos": ["{entrada}", "{saida}"],
  "le": ["abc"],
  "saida": "step",
  "origem": "de onde veio o programa",
  "limitacao": "o que ele perde na conversão"
}
```

3. Volte à tela: a ficha aparece com a situação dela. Pronta, a extensão entra no seletor de **Importar arquivo**.

| Campo | O que é |
|---|---|
| `programa` | Caminho completo, ou só o nome se o programa está no PATH |
| `argumentos` | Uma lista, um argumento por item. `{entrada}` e `{saida}` viram os caminhos dos arquivos |
| `le` | Extensões sem ponto. As que o Fenkra já lê não são aceitas |
| `saida` | Extensão de um formato que o Fenkra lê |
| `origem`, `limitacao` | Obrigatórios: vão para o relatório da importação |
| `entrada_no_lugar` | `true` passa o arquivo original, e não uma cópia. Use quando ele depende de arquivos vizinhos |
| `limite_s` | Tempo máximo em segundos. O padrão é 300 e o teto, 540 |

## O que esperar

- Chega a geometria. Comandos, esboços e parâmetros do original não vêm.
- O Fenkra não confere a conversão. O relatório diz quem converteu e o que a ficha declara que se perde.
- A ficha roda um programa no seu computador, com os seus direitos. Cadastre só o que você instalou e confia.
