# OBS Studio / Streaming & Recording (gatilhos)

Gatilhos para o início e o fim da transmissão e da gravação no OBS Studio.

## Streaming Started

- Classe: gatilho
- Código: 14005
- Tipo: ObsStreamingStarted
- Categoria: OBS Studio/Streaming & Recording
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando o OBS Studio inicia a transmissão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

- `obs.id`, `obs.name`, `obs.host`, `obs.studioVersion`, `obs.websocketVersion`, `connectionId`, `connectionName`: como em Connected.
- `eventType` e `obsEvent.eventType`: `StreamStateChanged`.
- `outputState` e `obsEvent.outputState`: `OBS_WEBSOCKET_OUTPUT_STARTED`.

### Quando

Quando o OBS informa que a saída de transmissão começou, e a conexão passa no filtro.

### Observações

- O estado "starting" que o OBS envia primeiro não dispara nada. Só os estados de iniciado e parado disparam.

## Streaming Stopped

- Classe: gatilho
- Código: 14006
- Tipo: ObsStreamingStopped
- Categoria: OBS Studio/Streaming & Recording
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando o OBS Studio encerra a transmissão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

O mesmo que Streaming Started, com `outputState` igual a `OBS_WEBSOCKET_OUTPUT_STOPPED`.

### Quando

Quando o OBS informa que a saída de transmissão parou, e a conexão passa no filtro.

### Observações

- Os estados "starting" e "stopping" que o OBS envia primeiro não disparam nada. Só os estados de iniciado e parado disparam.

## Recording Started

- Classe: gatilho
- Código: 14007
- Tipo: ObsRecordingStarted
- Categoria: OBS Studio/Streaming & Recording
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando o OBS Studio inicia uma gravação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

- `obs.id`, `obs.name`, `obs.host`, `obs.studioVersion`, `obs.websocketVersion`, `connectionId`, `connectionName`: como em Connected.
- `eventType` e `obsEvent.eventType`: `RecordStateChanged`.
- `outputState` e `obsEvent.outputState`: `OBS_WEBSOCKET_OUTPUT_STARTED`.

### Quando

Quando o OBS informa que a saída de gravação começou, e a conexão passa no filtro.

### Observações

- Os estados "starting" e "stopping" que o OBS envia primeiro não disparam nada. Só os estados de iniciado e parado disparam.

## Recording Stopped

- Classe: gatilho
- Código: 14008
- Tipo: ObsRecordingStopped
- Categoria: OBS Studio/Streaming & Recording
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando o OBS Studio encerra uma gravação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |

### Argumentos

O mesmo que Recording Started, com `outputState` igual a `OBS_WEBSOCKET_OUTPUT_STOPPED`.

### Quando

Quando o OBS informa que a saída de gravação parou, e a conexão passa no filtro.

### Observações

- Os estados "starting" e "stopping" que o OBS envia primeiro não disparam nada. Só os estados de iniciado e parado disparam.
