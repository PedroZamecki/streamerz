# Core / File IO (subações)

Subações que escrevem e leem arquivos de texto e verificam se um arquivo ou uma pasta existe.

## Write To File

- Classe: subação
- Código: 3
- Tipo: WriteToFile
- Categoria: Core/File IO
- Requisitos: nada

Escreve um texto em um arquivo. O arquivo é substituído ou o texto é acrescentado no fim.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo | `file` | O caminho do arquivo. |
| Texto | `text` | O texto a escrever. Pode ter várias linhas. |
| Acrescentar | `append` | Ligado: acrescenta o texto no fim do arquivo em vez de substituí-lo. |

### Argumentos

Nenhum valor definido.

### Observações

- As pastas até o arquivo são criadas quando faltam.
- Acrescentar começa uma linha nova primeiro quando o arquivo já existe (mesmo vazio), como o Streamer.bot faz:
  `\r\n` no Windows, `\n` no Linux. Um arquivo que ele cria começa com o texto.
- As variáveis do caminho e do texto são preenchidas primeiro.
- Uma escrita que falha é informada no registro e no resultado da execução da ação.

## Read Random Line From File

- Classe: subação
- Código: 5
- Tipo: ReadRandomLineFromFile
- Categoria: Core/File IO
- Requisitos: nada

Coloca em uma variável uma linha aleatória de um arquivo de texto.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo | `file` | O caminho do arquivo. |
| Trocar as variáveis | `parseVariables` | Ligado: as variáveis da linha são preenchidas. |
| Tipo automático | `autoType` | Ligado: uma linha que parece um número ou um booleano recebe esse tipo. |
| Nome da variável | `variableName` | A variável que recebe a linha. |

### Argumentos

- A variável indicada por `variableName` guarda a linha. Ela não é definida quando o arquivo não tem linhas ou não pode ser lido.

### Observações

- Valores antigos de Overwrite e Count vindos de importações são preservados na exportação. O Streamerz não os usa,
  por isso eles não aparecem como controles. A edição em JSON ainda mostra os dados preservados.

## Read Lines From File

- Classe: subação
- Código: 1006
- Tipo: ReadLinesFromFile
- Categoria: Core/File IO
- Requisitos: nada

Lê todas as linhas de um arquivo de texto.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo | `file` | O caminho do arquivo. |
| Trocar as variáveis | `parseVariables` | Ligado: as variáveis de cada linha são preenchidas. |
| Tipo automático | `autoType` | Ligado: uma linha que parece um número ou um booleano recebe esse tipo. |
| Nome da variável | `variableName` | A variável que recebe a lista de linhas. Pode ficar vazia. |

### Argumentos

- `fileFound`: verdadeiro quando o arquivo pôde ser lido.
- `lineCount`: o número de linhas.
- `line0`, `line1`... : cada linha, como foi lida.
- Com um nome de variável definido: a variável guarda a lista de linhas, `variable.count` guarda a quantidade e `variable[0]`, `variable[1]`... guardam cada linha.

### Observações

- Os valores do tipo `line0` são as linhas cruas. Parse Variables e Tipo automático só valem para a lista na variável.

## Read Specific Line From File

- Classe: subação
- Código: 1021
- Tipo: ReadSpecificLineFromFile
- Categoria: Core/File IO
- Requisitos: nada

Lê uma linha de um arquivo de texto pelo número dela.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo | `file` | O caminho do arquivo. |
| Trocar as variáveis | `parseVariables` | Ligado: as variáveis da linha são preenchidas. |
| Tipo automático | `autoType` | Ligado: uma linha que parece um número ou um booleano recebe esse tipo. |
| Número da linha | `count` | A linha a ler. A primeira linha é 1. |
| Nome da variável | `variableName` | A variável que recebe a linha. Vazio usa `line`. |

### Argumentos

- `fileFound`: verdadeiro quando o arquivo existe.
- A variável (`line` quando nenhuma é definida) guarda a linha. Ela não é definida quando o número está fora do intervalo ou o arquivo não pode ser lido.

## File Exists

- Classe: subação
- Código: 1039
- Tipo: FileExists
- Categoria: Core/File IO
- Requisitos: nada

Verifica se um arquivo existe.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Arquivo | `file` | O caminho a verificar. |
| Nome da variável | `variableName` | A variável que recebe verdadeiro ou falso. Vazio usa `fileExists`. |

### Argumentos

- A variável (`fileExists` quando nenhuma é definida) é verdadeira quando o caminho é um arquivo.

## Folder Exists

- Classe: subação
- Código: 1040
- Tipo: FolderExists
- Categoria: Core/File IO
- Requisitos: nada

Verifica se uma pasta existe.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pasta | `folder` | O caminho a verificar. |
| Nome da variável | `variableName` | A variável que recebe verdadeiro ou falso. Vazio usa `folderExists`. |

### Argumentos

- A variável (`folderExists` quando nenhuma é definida) é verdadeira quando o caminho é uma pasta.
