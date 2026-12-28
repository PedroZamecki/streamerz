# Servers & Remote / WebSocket Client (gatilhos)

Gatilhos para os clientes WebSocket que você configura na página Servidores: conexão, fechamento e mensagens.

## Open

- Classe: gatilho
- Código: 803
- Tipo: WebsocketClientOpen
- Categoria: Servers & Remote/WebSocket Client
- Requisitos: um cliente WebSocket na página Servidores

Inicia uma ação quando um cliente WebSocket se conecta ao endereço dele.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Cliente | `clientId` | O cliente a observar. O gatilho só corresponde a esse cliente. |

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que o cliente se conecta, inclusive depois de reconectar.

### Observações

- Um cliente só se conecta sozinho quando Conectar ao iniciar está ligado.

## Close

- Classe: gatilho
- Código: 804
- Tipo: WebsocketClientClose
- Categoria: Servers & Remote/WebSocket Client
- Requisitos: um cliente WebSocket na página Servidores

Inicia uma ação quando a conexão de um cliente WebSocket fecha.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Cliente | `clientId` | O cliente a observar. O gatilho só corresponde a esse cliente. |

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que a conexão fecha, e cada vez que uma tentativa de conectar falha.

### Observações

- Com Reconectar ligado, o cliente tenta de novo após o intervalo de nova tentativa (5 segundos por padrão) quando uma conexão cai.

## Message

- Classe: gatilho
- Código: 805
- Tipo: WebsocketClientMessage
- Categoria: Servers & Remote/WebSocket Client
- Requisitos: um cliente WebSocket na página Servidores

Inicia uma ação para cada mensagem que um cliente WebSocket recebe.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Cliente | `clientId` | O cliente a observar. O gatilho só corresponde a esse cliente. |

### Argumentos

- `message`: o texto da mensagem. Mensagens binárias são lidas como texto.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que o cliente recebe uma mensagem de texto ou binária.

### Observações

- Uma mensagem que leva um evento de instância remota também roda o gatilho remoto correspondente.
