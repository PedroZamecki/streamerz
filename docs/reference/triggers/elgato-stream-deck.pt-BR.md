# Elgato / Stream Deck (gatilhos)

Gatilhos para o Elgato Stream Deck: teclas pressionadas, o dispositivo conectando e desconectando e o servidor MCP do Stream Deck.

## Action

- Classe: gatilho
- Código: 17001
- Tipo: StreamDeckAction
- Categoria: Elgato/Stream Deck
- Requisitos: uma conexão com o Elgato Stream Deck (ainda não implementada)

Pensado para uma ação de tecla ou dial do Stream Deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do botão | `buttonId` | O ID do botão. Vazio: qualquer botão. |

### Argumentos

Nenhum valor definido.

### Quando

Nunca: o Streamer.bot 1.0.7 remove este gatilho das ações. Pressionar um botão executa a ação que o botão
indica, com `sdButtonId`, `sdButtonUuid` e os argumentos do próprio botão (`eventSource` é `streamdeck`).

## Connected

- Classe: gatilho
- Código: 17002
- Tipo: StreamDeckConnected
- Categoria: Elgato/Stream Deck
- Requisitos: uma conexão com o Elgato Stream Deck (ainda não implementada)

Pensado para um Stream Deck conectando.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | O nome do dispositivo. Vazio: qualquer dispositivo. |

### Argumentos

Nenhum valor definido.

### Quando

Quando o plugin do Stream Deck conecta ao servidor de Stream Deck (página Servidores). Sem outros argumentos.

## Disconnected

- Classe: gatilho
- Código: 17003
- Tipo: StreamDeckDisconnected
- Categoria: Elgato/Stream Deck
- Requisitos: uma conexão com o Elgato Stream Deck (ainda não implementada)

Pensado para um Stream Deck desconectando.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | O nome do dispositivo. Vazio: qualquer dispositivo. |

### Argumentos

Nenhum valor definido.

### Quando

Quando o plugin desconecta. Sem outros argumentos.

## Info

- Classe: gatilho
- Código: 17004
- Tipo: StreamDeckInfo
- Categoria: Elgato/Stream Deck
- Requisitos: uma conexão com o Elgato Stream Deck (ainda não implementada)

Pensado para as informações que um Stream Deck informa, como o layout.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | O nome do dispositivo. Vazio: qualquer dispositivo. |

### Argumentos

Nenhum valor definido.

### Quando

Nunca: o Streamer.bot 1.0.7 também não o dispara com o plugin atual, que não envia informações
do dispositivo.

## Mcp Connected

- Classe: gatilho
- Código: 21501
- Tipo: ElgatoStreamDeckMcpConnected
- Categoria: Elgato/Stream Deck
- Requisitos: o servidor MCP do Stream Deck (ainda não implementado)

Pensado para o servidor MCP do Stream Deck conectando.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto. O Streamerz ainda não dispara isto.

### Observações

- O Streamerz ainda não dispara isto.

## Mcp Disconnected

- Classe: gatilho
- Código: 21502
- Tipo: ElgatoStreamDeckMcpDisconnected
- Categoria: Elgato/Stream Deck
- Requisitos: o servidor MCP do Stream Deck (ainda não implementado)

Pensado para o servidor MCP do Stream Deck desconectando.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto. O Streamerz ainda não dispara isto.

### Observações

- O Streamerz ainda não dispara isto.
