# File & Process / File Tail (gatilhos)

Linhas novas acrescentadas a um arquivo que um observador de cauda acompanha (página Arquivos), como o registro de um jogo. Cada observador ativo
espera o sistema avisar que o arquivo mudou; nenhum roda quando não há nenhum. Os argumentos são
os do Streamer.bot 1.0.7 (conferidos com `dev/sb-probe.py`).

## Changed

- Classe: gatilho
- Código: 511
- Tipo: FileTailChanged
- Categoria: File & Process/File Tail
- Requisitos: um observador de cauda na página Arquivos

Inicia as ações dele a cada linha nova do arquivo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Acompanhar arquivo | `tailId` | Só linhas deste observador. Vazio: qualquer um. |

### Argumentos

- `filePath`: o caminho do arquivo.
- `fileName`: o nome dele.
- `line`: a linha nova, sem a quebra de linha.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/File IO/File Tail`) e `eventSource` (`filetail`).

### Quando

Quando uma linha está completa (a quebra de linha foi escrita): uma linha escrita em partes dispara uma vez.

### Observações

- Linhas que já estavam no arquivo quando o observador começa não disparam. Um arquivo que ainda não existe é lido desde
  o começo assim que aparece.
- Um arquivo que fica menor (reescrito, rotacionado) é acompanhado a partir do novo fim, como o Streamer.bot faz.
