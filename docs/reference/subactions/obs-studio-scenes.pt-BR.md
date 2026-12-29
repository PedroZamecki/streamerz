# OBS Studio / Scenes (subações)

Subações que trabalham com as fontes e os filtros de uma cena.

## Set Scene Filter State

- Classe: subação
- Código: 47
- Tipo: ObsSceneFilterState
- Categoria: OBS Studio/Scenes
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Ativa, desativa ou alterna um filtro em uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena que tem o filtro. As variáveis são preenchidas primeiro. |
| Filtro | `filterName` | O nome do filtro. As variáveis são preenchidas primeiro. |
| Estado | `state` | Ativar, Desativar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações

- O filtro é procurado na própria cena, então o nome da cena é usado como nome da fonte.

## Get Scene Item Properties

- Classe: subação
- Código: 324
- Tipo: ObsGetSceneItemProperties
- Categoria: OBS Studio/Scenes
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Lê posição, tamanho, rotação, corte, visibilidade, mudo e trava de uma fonte em uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena que contém a fonte. As variáveis são preenchidas primeiro. |
| Fonte | `sourceName` | A fonte a ler. As variáveis são preenchidas primeiro. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `props._json` | Todas as propriedades em um único texto JSON. |
| `props.name`, `props.itemId` | O nome da fonte e o ID dela na cena. |
| `props.position.x`, `props.position.y`, `props.position.alignment` | A posição. |
| `props.rotation`, `props.scale.x`, `props.scale.y` | A rotação e a escala. |
| `props.crop.top`, `props.crop.right`, `props.crop.bottom`, `props.crop.left` | O corte. |
| `props.visible`, `props.muted`, `props.locked` | A visibilidade, o mudo e a trava. |
| `props.bounds.*`, `props.width`, `props.height`, `props.sourceWidth`, `props.sourceHeight` | Os limites e os tamanhos. |

### Observações

- Se a fonte não está na cena, nenhum argumento é definido.

## Hide Scene's Sources

- Classe: subação
- Código: 325
- Tipo: ObsHideSceneSources
- Categoria: OBS Studio/Scenes
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Esconde todas as fontes de uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Set Random Scene Source Visible

- Classe: subação
- Código: 326
- Tipo: ObsSetRandomSceneSourceVisible
- Categoria: OBS Studio/Scenes
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Mostra uma fonte de uma cena, sorteada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | A cena. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Só a fonte sorteada é mostrada. As outras mantêm o estado.
