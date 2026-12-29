# OBS Studio / Connection (gatilhos)

Gatilhos para a conexão obs-websocket com o OBS Studio: quando o Streamerz entra e quando ela cai.

## Connected

- Classe: gatilho
- Código: 14001
- Tipo: ObsConnected
- Categoria: OBS Studio/Connection
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando o Streamerz conecta ao OBS Studio e a conexão é identificada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

- `obs.id`: o ID da conexão.
- `obs.name`: o nome da conexão.
- `obs.host`: o host e a porta da conexão.
- `obs.studioVersion`: a versão do OBS Studio, como o OBS informou.
- `obs.websocketVersion`: a versão do obs-websocket, como o OBS informou.
- `connectionId`: o mesmo que `obs.id`.
- `connectionName`: o mesmo que `obs.name`.

### Quando

Cada vez que a conexão é identificada, inclusive depois de reconectar.

### Observações

- Uma conexão que nunca entra (uma senha errada, por exemplo) não dispara este gatilho.

## Disconnected

- Classe: gatilho
- Código: 14002
- Tipo: ObsDisconnected
- Categoria: OBS Studio/Connection
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando uma conexão que estava identificada cai, ou quando é desconectada de propósito.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

O mesmo que Connected.

### Quando

Quando uma conexão identificada fecha: a pessoa a desconecta, ou o OBS ou a rede a derruba.

### Observações

- Uma conexão que falhou antes de ser identificada não dispara este gatilho.
