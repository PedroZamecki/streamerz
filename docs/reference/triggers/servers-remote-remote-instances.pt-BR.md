# Servers & Remote / Remote Instances (gatilhos)

Gatilhos para instâncias remotas. No Streamerz, uma instância é outro Streamerz (ou Streamer.bot) a cujo
servidor WebSocket um dos seus clientes WebSocket (página Servidores) se conecta: quando o servidor dele diz quem é,
passa a ser uma instância remota, e Send Remote Trigger e Send Remote Signal a alcançam. (O Streamer.bot liga as
instâncias dele pelo site, que o Streamerz não usa.)

## Connected

- Classe: gatilho
- Código: 29001
- Tipo: StreamerBotRemoteInstanceConnected
- Categoria: Servers & Remote/Remote Instances
- Requisitos: um cliente WebSocket (página Servidores) conectado ao servidor WebSocket de outra instância

Dispara quando uma instância remota se conecta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância a corresponder. Vazio ou `Any` corresponde a qualquer instância. |

### Argumentos

- `instanceId`: o ID da instância.
- `instanceName`: o nome da instância.

### Quando

Quando uma conexão de cliente WebSocket é feita, ou quando um cliente se conecta ao servidor WebSocket.

### Observações

- Um cliente conectado ao servidor WebSocket recebe o ID `remote-N` e o nome `Client N`, em que N conta as conexões.

## Disconnected

- Classe: gatilho
- Código: 29002
- Tipo: StreamerBotRemoteInstanceDisconnected
- Categoria: Servers & Remote/Remote Instances
- Requisitos: um cliente WebSocket (página Servidores) conectado ao servidor WebSocket de outra instância

Dispara quando uma instância remota se desconecta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância a corresponder. Vazio ou `Any` corresponde a qualquer instância. |

### Argumentos

- `instanceId`: o ID da instância.
- `instanceName`: o nome da instância.

### Quando

Quando uma conexão de cliente WebSocket fecha, ou quando um cliente do servidor WebSocket se desconecta.

### Observações

Nenhum.

## Trigger

- Classe: gatilho
- Código: 29003
- Tipo: StreamerBotRemoteInstanceTrigger
- Categoria: Servers & Remote/Remote Instances
- Requisitos: um cliente WebSocket (página Servidores) conectado ao servidor WebSocket de outra instância

Dispara quando uma instância remota envia um gatilho.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância a corresponder. Vazio ou `Any` corresponde a qualquer instância. |
| Nome do evento | `eventName` | O nome de evento a corresponder. Vazio corresponde a qualquer nome. |

### Argumentos

- `instanceId`: o ID da instância, ou `Any` quando quem enviou não informou.
- `eventName`: o nome do evento que quem enviou usou.
- Os argumentos que quem enviou mandou junto com o gatilho.

### Quando

Quando um gatilho chega de uma instância remota: por uma conexão de cliente WebSocket, pelo servidor WebSocket (pedidos `ExecuteRemoteTrigger`, `SendRemoteTrigger` ou `RemoteTrigger`), ou quando a subação Send Remote Trigger roda no Streamerz.

### Observações

- A subação Send Remote Trigger também dispara este gatilho no Streamerz que o enviou.

## Signal

- Classe: gatilho
- Código: 29004
- Tipo: StreamerBotRemoteInstanceSignal
- Categoria: Servers & Remote/Remote Instances
- Requisitos: um cliente WebSocket (página Servidores) conectado ao servidor WebSocket de outra instância

Dispara quando uma instância remota envia um sinal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Instância | `instanceId` | O ID da instância a corresponder. Vazio ou `Any` corresponde a qualquer instância. |
| Nome do sinal | `signalName` | O nome do sinal a corresponder. Vazio corresponde a qualquer nome de sinal. |

### Argumentos

- `instanceId`: o ID da instância, ou `Any` quando quem enviou não informou.
- `signalName`: o nome do sinal que quem enviou usou.
- Os argumentos que quem enviou mandou junto com o sinal.

### Quando

Quando um sinal chega de uma instância remota: por uma conexão de cliente WebSocket, pelo servidor WebSocket (pedidos `SendRemoteSignal` ou `RemoteSignal`), ou quando a subação Send Remote Signal roda no Streamerz.

### Observações

- Um sinal que ninguém está esperando é guardado, e a próxima subação Wait For Remote Signal o pega.
- A subação Send Remote Signal também dispara este gatilho no Streamerz que o enviou.
