# OBS Studio / Sources (subações)

Subações que mudam uma fonte no OBS: visibilidade, filtros, mudo, faixa de áudio, texto, cor, arquivo de mídia e URL do navegador.

## Set Source Visibility State

- Classe: subação
- Código: 30
- Tipo: ObsSourceVisbility
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Mostra, esconde ou alterna uma fonte em uma cena. A fonte é procurada pelo nome nessa cena. Se ela não está na cena, nada acontece.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | O nome da cena. As variáveis são preenchidas primeiro. |
| Fonte | `sourceName` | O nome da fonte nessa cena. As variáveis são preenchidas primeiro. |
| Estado | `state` | Mostrar, Esconder ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações


## Hide Group's Sources

- Classe: subação
- Código: 32
- Tipo: ObsHideGroupSources
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Esconde todas as fontes dentro de um grupo do OBS.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Grupo | `groupName` | O nome do grupo. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O nome do grupo é o que se procura no OBS. O campo Cena não é usado.

## Set Source Filter State

- Classe: subação
- Código: 35
- Tipo: ObsSourceFilterState
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Ativa, desativa ou alterna um filtro em uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte que tem o filtro. As variáveis são preenchidas primeiro. |
| Filtro | `filterName` | O nome do filtro. As variáveis são preenchidas primeiro. |
| Estado | `state` | Ativar, Desativar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações


## Flip Source

- Classe: subação
- Código: 36
- Tipo: ObsFlipSource
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Espelha uma fonte na horizontal, na vertical ou nas duas. Ele inverte a escala atual, então espelhar duas vezes volta a fonte ao que era.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Modo de espelhar | `flipMode` | Horizontal, Vertical ou Ambos, guardado como 0, 1, 2. |
| Cena | `sceneName` | A cena que contém a fonte. As variáveis são preenchidas primeiro. |
| Fonte | `sourceName` | A fonte a espelhar. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Rotate Source

- Classe: subação
- Código: 37
- Tipo: ObsRotateSource
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define a rotação de uma fonte nos graus informados. Com Somar ligado, os graus são somados à rotação atual.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Graus | `degrees` | Um número de graus. |
| Somar | `additive` | Ligado: soma à rotação atual. Desligado: define a rotação. |
| Cena | `sceneName` | A cena que contém a fonte. As variáveis são preenchidas primeiro. |
| Fonte | `sourceName` | A fonte a girar. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O resultado é reduzido a 360 graus (módulo).

## Set Browser Source URL

- Classe: subação
- Código: 38
- Tipo: ObsSetBrowserSourceUrl
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define a configuração `url` de uma fonte de navegador.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de navegador. As variáveis são preenchidas primeiro. |
| URL | `url` | O novo endereço. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.

## Set GDI Text

- Classe: subação
- Código: 39
- Tipo: ObsSetGdiText
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define a configuração `text` de uma fonte de texto.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de texto. As variáveis são preenchidas primeiro. |
| Texto | `text` | O novo texto. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.

## Hide Source's Filters

- Classe: subação
- Código: 41
- Tipo: ObsHideSourceFilters
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Desativa todos os filtros de uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte cujos filtros são desligados. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.

## Set Source Mute State

- Classe: subação
- Código: 42
- Tipo: ObsSourceMuteState
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Silencia, reativa ou alterna o áudio de uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte. As variáveis são preenchidas primeiro. |
| Estado | `state` | Silenciar, Reativar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações


## Set Source Audio Track State

- Classe: subação
- Código: 44
- Tipo: ObsSetAudioTrackState
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Liga, desliga ou alterna uma faixa de áudio de uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte. As variáveis são preenchidas primeiro. |
| Faixa | `track` | Faixa 1 a Faixa 6, guardada de 0 a 5. |
| Estado | `state` | Ativar, Desativar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações


## Set Media State

- Classe: subação
- Código: 49
- Tipo: ObsSetMediaState
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Controla uma fonte de mídia: tocar, pausar, parar, reiniciar, próxima ou anterior.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de mídia. As variáveis são preenchidas primeiro. |
| Estado | `state` | Tocar, Pausar, Reiniciar, Parar, Próxima ou Anterior, guardado de 0 a 5. |

### Argumentos

Nenhum valor definido.

### Observações

- Qualquer valor acima de 4 é Anterior.

## Set Media Source File

- Classe: subação
- Código: 322
- Tipo: ObsSetMediaSourceFile
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define o arquivo que uma fonte de mídia toca (a configuração `local_file` dela).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de mídia. As variáveis são preenchidas primeiro. |
| Nome do arquivo | `fileName` | O caminho do arquivo. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.

## Set Image Source File

- Classe: subação
- Código: 323
- Tipo: ObsSetImageSourceFile
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define o arquivo que uma fonte de imagem mostra (a configuração `file` dela).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de imagem. As variáveis são preenchidas primeiro. |
| Nome do arquivo | `fileName` | O caminho do arquivo. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.

## Set Color Source Color

- Classe: subação
- Código: 327
- Tipo: ObsSetColorSourceColor
- Categoria: OBS Studio/Sources
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Define a cor de uma fonte de cor. Com Aleatório ligado, uma cor é sorteada a cada vez.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de cor. As variáveis são preenchidas primeiro. |
| Cor | `color` | Uma cor hexadecimal: `RRGGBB` ou `#RRGGBB`, ou `AARRGGBB` para uma cor com transparência. |
| Aleatório | `random` | Ligado: sorteia uma cor e ignora Cor. |

### Argumentos

Nenhum valor definido.

### Observações

- Um texto que não é uma cor hexadecimal vira preto opaco.
- O campo Cena não é usado. A fonte é procurada pelo nome no OBS.
