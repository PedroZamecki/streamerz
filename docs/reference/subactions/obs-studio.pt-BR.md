# OBS Studio (subações)

Subações que controlam o OBS como um todo: transmissão, gravação, cena de programa, capturas de tela, requisições cruas e status.

## Streaming

- Classe: subação
- Código: 33
- Tipo: ObsStreaming
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Inicia, para ou alterna a transmissão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Estado | `state` | Iniciar, Parar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações


## Set Active Scene

- Classe: subação
- Código: 34
- Tipo: ObsSetActiveScene
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Troca o OBS para a cena informada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena para a qual trocar. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Get Current Scene

- Classe: subação
- Código: 43
- Tipo: ObsGetCurrentScene
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Lê a cena que está na saída de programa do OBS.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `currentScene` | O nome da cena atual. Só é definido quando o OBS responde. |

## Recording

- Classe: subação
- Código: 45
- Tipo: ObsRecording
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Inicia, para, pausa, retoma ou alterna a gravação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Estado | `state` | Iniciar, Parar, Pausar, Retomar ou Alternar, guardado de 0 a 4. |

### Argumentos

Nenhum valor definido.

### Observações


## Raw

- Classe: subação
- Código: 46
- Tipo: ObsRaw
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Envia qualquer requisição do OBS WebSocket e guarda a resposta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Tipo de pedido | `name` | O nome da requisição, como `GetVersion`. Usado quando o JSON cru não tem `requestType`. |
| Prefixo | `prefix` | O começo dos nomes de argumento da resposta. Padrão `obsRaw`. |
| JSON bruto | `raw` | Um objeto JSON com `requestType` e `requestData`. As variáveis são preenchidas primeiro. |
| Resultados nos argumentos | `resultsToArgs` | Ligado por padrão. Acrescenta a resposta aos argumentos. |

### Argumentos

Com Resultados nos argumentos ligado, cada chave da resposta é acrescentada sob o prefixo, com pontos entre os nomes. Por exemplo, `obsRaw.currentProgramSceneName`. Listas acrescentam `[0]`, `[1]` e assim por diante.

### Observações

- Se o JSON cru tem um `requestType`, esse nome é usado e Tipo de requisição é ignorado. Uma forma antiga do JSON cru guarda só os dados da requisição, e aí Tipo de requisição dá o nome.
- Se o JSON cru não é um JSON válido, a requisição é enviada com dados vazios.

## Take Screenshot

- Classe: subação
- Código: 48
- Tipo: ObsTakeScreenshot
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Salva uma captura de tela de uma fonte, ou da cena quando nenhuma fonte é definida.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena. Usada quando Fonte está vazia. As variáveis são preenchidas primeiro. |
| Fonte | `sourceName` | A fonte a capturar. As variáveis são preenchidas primeiro. |
| Caminho do arquivo | `path` | Onde salvar o arquivo. A extensão define o formato da imagem, e PNG é usado quando não há nenhuma. |
| Qualidade | `quality` | Um número inteiro, passado ao OBS como qualidade de compressão. |

### Argumentos

Nenhum valor definido.

## Get Status

- Classe: subação
- Código: 328
- Tipo: ObsGetStatus
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Lê se o OBS está conectado, transmitindo e gravando.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `obs.isConnected` | Verdadeiro quando o OBS respondeu à consulta de status da transmissão. |
| `obs.isStreaming` | Verdadeiro quando a transmissão está rodando. |
| `obs.isRecording` | Verdadeiro quando a gravação está rodando. |

## Create Record Chapter

- Classe: subação
- Código: 329
- Tipo: ObsCreateRecordChapter
- Categoria: OBS Studio
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Adiciona um marcador de capítulo à gravação atual.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Nome do capítulo | `chapterName` | O nome do capítulo. As variáveis são preenchidas primeiro. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `success` | Verdadeiro quando o OBS aceitou o capítulo. |
