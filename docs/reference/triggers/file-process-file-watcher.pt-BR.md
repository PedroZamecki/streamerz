# File & Process / File Watcher (gatilhos)

Mudanças nos arquivos que um observador de arquivos acompanha (página Arquivos: uma pasta ou um arquivo, um filtro como
`*.txt` e se as pastas de dentro contam). Cada observador ativo espera o sistema (inotify no Linux,
ReadDirectoryChangesW no Windows); nenhum roda quando não há nenhum. Os argumentos são os do Streamer.bot 1.0.7
(conferidos com `dev/sb-probe.py`).

## Changed

- Classe: gatilho
- Código: 501
- Tipo: FileWatcherChanged
- Categoria: File & Process/File Watcher
- Requisitos: um observador de arquivos na página Arquivos

Inicia as ações dele quando um arquivo observado é escrito.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Observador | `watcherId` | Só mudanças deste observador. Vazio: qualquer um. |

### Argumentos

- `watcherFolder`: a pasta (ou o arquivo) do observador.
- `watcherFilter`: o filtro dele.
- `fullPath`: o caminho completo do arquivo.
- `fileName`: o nome, com a extensão.
- `changeType`: `Changed`.
- `fileWasDeleted`: verdadeiro quando o arquivo já tinha sumido na hora da leitura.
- `fileSize`: o tamanho em bytes; `empty`: se está vazio.
- Com "Acrescentar as linhas do arquivo": `lineCount`, `line0`.. e `lineEscaped0`.. (codificadas para URL, `+` para espaços).
- Com "Ler o arquivo como JSON": os valores dele, achatados (`a.b`, `list[0]`), no lugar das linhas.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/File/Folder Watcher`) e `eventSource` (`filewatcher`).

### Quando

Depois que as escritas no arquivo se acalmam (escritas com um décimo de segundo de diferença são uma mudança).

### Observações

- Um arquivo criado vazio (`touch`) só dispara Created; uma pasta não dispara nada.

## Created

- Classe: gatilho
- Código: 502
- Tipo: FileWatcherCreated
- Categoria: File & Process/File Watcher
- Requisitos: um observador de arquivos na página Arquivos

Inicia as ações dele quando um arquivo aparece em uma pasta observada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Observador | `watcherId` | Só mudanças deste observador. Vazio: qualquer um. |

### Argumentos

- `watcherFolder`: a pasta (ou o arquivo) do observador.
- `watcherFilter`: o filtro dele.
- `fullPath`: o caminho completo do arquivo.
- `fileName`: o nome, com a extensão.
- `changeType`: `Created`.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/File/Folder Watcher`) e `eventSource` (`filewatcher`).

### Quando

Quando o arquivo é criado ou movido para dentro.

## Deleted

- Classe: gatilho
- Código: 503
- Tipo: FileWatcherDeleted
- Categoria: File & Process/File Watcher
- Requisitos: um observador de arquivos na página Arquivos

Inicia as ações dele quando um arquivo é apagado de uma pasta observada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Observador | `watcherId` | Só mudanças deste observador. Vazio: qualquer um. |

### Argumentos

- `watcherFolder`: a pasta (ou o arquivo) do observador.
- `watcherFilter`: o filtro dele.
- `fullPath`: o caminho completo do arquivo.
- `fileName`: o nome, com a extensão.
- `changeType`: `Deleted`.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/File/Folder Watcher`) e `eventSource` (`filewatcher`).

### Quando

Quando o arquivo é apagado ou movido para fora.

## Renamed

- Classe: gatilho
- Código: 504
- Tipo: FileWatcherRenamed
- Categoria: File & Process/File Watcher
- Requisitos: um observador de arquivos na página Arquivos

Inicia as ações dele quando um arquivo de uma pasta observada é renomeado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Observador | `watcherId` | Só mudanças deste observador. Vazio: qualquer um. |

### Argumentos

- `watcherFolder`, `watcherFilter`.
- `oldFullPath`, `oldFilename`: o caminho e o nome de antes.
- `fullPath`, `fileName`: os de depois.
- `changeType`: `Renamed`.
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/File/Folder Watcher`) e `eventSource` (`filewatcher`).

### Quando

Quando o arquivo é renomeado (ou movido dentro da pasta).
