# Streamlabs Desktop / Sources (subações)

Fontes em uma cena do Streamlabs Desktop: visibilidade, mudo, espelhamento, rotação, texto, URL e filtros. Rodam em uma conexão com o Streamlabs Desktop.

Cada uma destas subações tem um campo Conexão. Vazio (ou o ID só de zeros) usa a conexão padrão, ou a primeira quando nenhuma é a padrão. Os campos de nome (cena, fonte, grupo, filtro, URL, texto) são preenchidos com variáveis primeiro. Onde o nome de cena está vazio, usa-se a cena ativa. Quando um nome de fonte corresponde a mais de uma cópia em uma cena (saída dupla), o campo Exibição escolhe quais cópias mudam.

## Set Source Visibility State

- Classe: subação
- Código: 401
- Tipo: Set Source Visibility State
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Mostra, esconde ou alterna uma fonte em uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Estado | `state` | 0 Visível, 1 Oculto, 2 Alternar. |
| Tela | `display` | 0 Ambos, 1 Horizontal, 2 Vertical. |

### Argumentos

Nenhum valor definido.

### Observações

- Um nome de cena que não existe é registrado como erro e nada muda. Um nome de fonte que não está na cena não faz nada.

## Set Source Filter State

- Classe: subação
- Código: 406
- Tipo: Set Source Filter State
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Mostra, esconde ou alterna um filtro de uma fonte. O filtro é encontrado pelo nome em cada cópia da fonte na cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Filtro | `filterName` | O nome do filtro. |
| Estado | `state` | 0 Visível, 1 Oculto, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Filtros com outro nome não são tocados.

## Flip Source

- Classe: subação
- Código: 407
- Tipo: Flip Source
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Espelha uma fonte na horizontal, na vertical ou nas duas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Espelhar | `flipMode` | 0 Horizontal, 1 Vertical, 2 Ambos. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Tela | `display` | 0 Ambos, 1 Horizontal, 2 Vertical. |

### Argumentos

Nenhum valor definido.

## Rotate Source

- Classe: subação
- Código: 408
- Tipo: Rotate Source
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Gira uma fonte até um ângulo, ou por um ângulo quando Somar está ligado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Graus | `degrees` | Um número de graus. |
| Somar (girar mais, não até) | `additive` | Ligado: gira os graus informados. Desligado: gira até eles. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Tela | `display` | 0 Ambos, 1 Horizontal, 2 Vertical. |

### Argumentos

Nenhum valor definido.

## Set Browser Source URL

- Classe: subação
- Código: 409
- Tipo: Set Browser Source URL
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Define a URL de uma fonte de navegador.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| URL | `url` | O novo endereço. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz muda a configuração `url` da fonte no Streamlabs, em cada cópia da fonte.

## Set GDI Text

- Classe: subação
- Código: 410
- Tipo: Set GDI Text
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Define o texto de uma fonte de texto GDI.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Texto | `text` | O novo texto, com várias linhas. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz muda a configuração `text` da fonte no Streamlabs, em cada cópia da fonte.

## Hide Source's Filters

- Classe: subação
- Código: 412
- Tipo: Hide Source's Filters
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Esconde todos os filtros de uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |

### Argumentos

Nenhum valor definido.

### Observações

- Todos os filtros da fonte são escondidos, qualquer que fosse o estado.

## Set Source Mute State

- Classe: subação
- Código: 413
- Tipo: Set Source Mute State
- Categoria: Streamlabs Desktop/Sources
- Requisitos: uma conexão com o Streamlabs Desktop

Silencia, reativa ou alterna uma fonte de áudio em uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Estado | `state` | 0 Mudo, 1 Com som, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Só fontes de áudio correspondem. Uma fonte sem áudio não faz nada.
