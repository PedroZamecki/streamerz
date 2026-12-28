# Elgato / Stream Deck (subações)

Título, fundo, estado e valor dos botões do Elgato Stream Deck, pelo próprio plugin
de Stream Deck do Streamer.bot (`bot.streamer.streamdeck`). Ligue o servidor de Stream Deck na página Servidores
(porta 8059, como o do Streamer.bot) e adicione-o como instância no plugin. Cada subação é enviada a todos os
plugins conectados, nas mensagens que o Streamer.bot envia (conferidas com o Streamer.bot 1.0.7); o plugin
encontra o botão pelo ID (o `sdButtonId` que um botão passa quando é pressionado).

## Set Title

- Classe: subação
- Código: 11001
- Tipo: StreamDeckSetTitle
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Define o título de um botão do Stream Deck. O ID do botão e o título são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão a mudar. |
| Título | `title` | Texto. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Estado é o estado do botão a que o título se refere (0 ou 1).

## Set Background

- Classe: subação
- Código: 11002
- Tipo: StreamDeckSetBackground
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Define a imagem e a cor de fundo de um botão do Stream Deck. O ID do botão, a imagem e a cor são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão a mudar. |
| Imagem | `image` | Texto. |
| Cor | `color` | Texto. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- O estado funciona como em Set Title.

## Set State

- Classe: subação
- Código: 11004
- Tipo: StreamDeckSetState
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Define o estado de um botão do Stream Deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão a mudar. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

### Observações


## Show Alert

- Classe: subação
- Código: 11005
- Tipo: StreamDeckShowAlert
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Mostra um alerta em um botão do Stream Deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão onde mostrar o alerta. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviado ao plugin, que faz o botão piscar.

## Show Ok

- Classe: subação
- Código: 11006
- Tipo: StreamDeckShowOk
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Mostra um sinal de OK em um botão do Stream Deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão onde mostrar o sinal. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviado ao plugin, que faz o botão piscar.

## Toggle State

- Classe: subação
- Código: 11007
- Tipo: StreamDeckToggleState
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Inverte o estado de um botão do Stream Deck, de ligado para desligado ou o contrário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão a mudar. |

### Argumentos

Nenhum valor definido.

### Observações


## Set Value

- Classe: subação
- Código: 11008
- Tipo: StreamDeckSetStatus
- Categoria: Elgato/Stream Deck
- Requisitos: nada

Define o texto de valor de um botão do Stream Deck. O ID do botão e o valor são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | Texto. O botão a mudar. |
| Valor | `value` | Texto. |

### Argumentos

Nenhum valor definido.

### Observações


## Execute MCP Action

- Classe: subação
- Código: 14701
- Tipo: ElgatoStreamDeckMcpExecuteAction
- Categoria: Elgato/Stream Deck
- Requisitos: o app do Stream Deck (ainda não usado)

Executa uma ação MCP do Stream Deck.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.
- Quando ela chega ao motor, o Streamerz registra isso uma vez e a pula.
