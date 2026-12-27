# External converter

[Português](conversor-externo.md) · **English**

Fenkra reads public formats. It does not decode closed formats. If you have a program installed that converts such a
format, Fenkra can call it and import the result.

## How to register one

1. Open the **Supported formats** screen and see the folder under **External converters**. On Windows it is
   `%APPDATA%/Fenkra/conversores`; the `FENKRA_CONVERSORES` variable changes the folder.
2. Create one `.json` file per converter in it:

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

3. Go back to the screen: the entry appears with its status. Once ready, the extension shows up in the **Import file**
   picker.

| Field | What it is |
|---|---|
| `programa` | Full path, or just the name if the program is on the PATH |
| `argumentos` | A list, one argument per item. `{entrada}` and `{saida}` become the file paths |
| `le` | Extensions without the dot. Those Fenkra already reads are not accepted |
| `saida` | Extension of a format Fenkra reads |
| `origem`, `limitacao` | Required: they go into the import report |
| `entrada_no_lugar` | `true` passes the original file rather than a copy. Use it when it depends on neighboring files |
| `limite_s` | Maximum time in seconds. The default is 300 and the ceiling 540 |

## What to expect

- The geometry arrives. Commands, sketches and parameters of the original do not come.
- Fenkra does not check the conversion. The report says who converted it and what the entry declares is lost.
- The entry runs a program on your computer, with your permissions. Register only what you installed and trust.
