# Servers & Remote / Custom WebSocket Server (gatilhos)

Conexões e mensagens nos servidores WebSocket personalizados que você configura na página Servidores.

## Server Open

- Classe: gatilho
- Código: 2001
- Tipo: WebsocketCustomServerOpen
- Categoria: Servers & Remote/Custom WebSocket Server
- Requisitos: um servidor WebSocket personalizado na página Servidores, iniciado

Inicia uma ação quando um cliente se conecta ao servidor personalizado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Servidor | `serverId` | O servidor a observar. O gatilho só corresponde a esse servidor. |

### Argumentos

- `sessionId`: um ID para esta conexão. Cada cliente tem o seu.
- `ip`: o endereço do cliente.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que um cliente se conecta.

### Observações

- Um servidor personalizado só inicia sozinho quando está definido para isso.

## Server Close

- Classe: gatilho
- Código: 2002
- Tipo: WebsocketCustomServerClose
- Categoria: Servers & Remote/Custom WebSocket Server
- Requisitos: um servidor WebSocket personalizado na página Servidores, iniciado

Inicia uma ação quando um cliente se desconecta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Servidor | `serverId` | O servidor a observar. O gatilho só corresponde a esse servidor. |

### Argumentos

- `sessionId`: o ID da conexão que fechou.
- `ip`: o endereço do cliente.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que um cliente se desconecta.

## Server Message

- Classe: gatilho
- Código: 2003
- Tipo: WebsocketCustomServerMessage
- Categoria: Servers & Remote/Custom WebSocket Server
- Requisitos: um servidor WebSocket personalizado na página Servidores, iniciado

Inicia uma ação para cada mensagem que um cliente envia ao servidor personalizado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Servidor | `serverId` | O servidor a observar. O gatilho só corresponde a esse servidor. |

### Argumentos

- `sessionId`: o ID da conexão que enviou a mensagem.
- `ip`: o endereço do cliente.
- `data`: o texto da mensagem. Mensagens binárias são lidas como texto.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que um cliente envia uma mensagem de texto ou binária.
