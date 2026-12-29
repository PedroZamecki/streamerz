# OBS Studio / Events (gatilhos)

Gatilhos para os eventos que o OBS Studio envia pelo obs-websocket: todos os eventos, e os eventos de fornecedor que os plugins enviam.

## Event

- Classe: gatilho
- Código: 14003
- Tipo: ObsEvent
- Categoria: OBS Studio/Events
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara para cada evento do OBS que passa nos filtros dele. Os eventos de cena, transmissão e gravação também disparam os gatilhos próprios.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Tipo de evento (vazio: qualquer) | `eventType` | O tipo de evento do OBS, como `CurrentProgramSceneChanged`. Comparado sem diferenciar maiúsculas. Vazio: qualquer evento. |

### Argumentos

- `obs.id`, `obs.name`, `obs.host`, `obs.studioVersion`, `obs.websocketVersion`, `connectionId`, `connectionName`: como em Connected.
- `eventType` e `obsEvent.eventType`: o tipo do evento.
- Cada chave dos dados do evento, como está e com o prefixo `obsEvent.`. Por exemplo, `sceneName` e `obsEvent.sceneName`.

### Quando

Quando o OBS envia um evento em uma das assinaturas que o Streamerz pede, e a conexão e o tipo de evento passam nos filtros.

### Observações

- Cada evento dispara uma vez por gatilho correspondente, então uma ação com dois gatilhos correspondentes roda duas vezes.

## Vendor Event

- Classe: gatilho
- Código: 14009
- Tipo: ObsVendorEvent
- Categoria: OBS Studio/Events
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz, e um plugin que envie eventos de fornecedor

Dispara quando o OBS recebe um evento de fornecedor de um plugin.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Fornecedor (vazio: qualquer) | `vendorName` | O nome do fornecedor que enviou o evento. Comparado sem diferenciar maiúsculas. |
| Tipo de evento (vazio: qualquer) | `eventType` | O tipo de evento do fornecedor. Comparado sem diferenciar maiúsculas. |

### Argumentos

- `obs.id`, `obs.name`, `obs.host`, `obs.studioVersion`, `obs.websocketVersion`, `connectionId`, `connectionName`: como em Connected.
- `eventType` e `obsEvent.eventType`: `VendorEvent`.
- `obsVendorEvent.vendor`: o nome do fornecedor.
- `obsVendorEvent.event`: o tipo de evento do fornecedor.
- As chaves dos dados do evento, como em Event.

### Quando

Quando o OBS envia um `VendorEvent` e a conexão, o fornecedor e o tipo de evento passam nos filtros.

### Observações

- Cada evento dispara uma vez por gatilho correspondente, então uma ação com dois gatilhos correspondentes roda duas vezes.
