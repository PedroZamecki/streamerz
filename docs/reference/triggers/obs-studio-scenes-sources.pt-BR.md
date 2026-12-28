# OBS Studio / Scenes & Sources (gatilhos)

Gatilhos para mudanças de cena no OBS Studio.

## Scene Changed

- Classe: gatilho
- Código: 14004
- Tipo: ObsSceneChanged
- Categoria: OBS Studio/Scenes & Sources
- Requisitos: uma conexão com o OBS Studio (obs-websocket) configurada no Streamerz

Dispara quando a cena de programa ativa no OBS Studio muda.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (vazio: qualquer) | `connectionId` | O ID da conexão com o OBS. Vazio: qualquer conexão. |
| Cena (vazio: qualquer) | `sceneName` | O nome da cena. Comparado sem diferenciar maiúsculas. Vazio: qualquer cena. |

### Argumentos

- `obs.id`, `obs.name`, `obs.host`, `obs.studioVersion`, `obs.websocketVersion`, `connectionId`, `connectionName`: como em Connected.
- `eventType` e `obsEvent.eventType`: `CurrentProgramSceneChanged`.
- `sceneName` e `obs.sceneName`: o nome da nova cena.
- `obs.oldSceneName`: a cena que estava ativa antes, como o Streamerz viu por último. Vazio quando o Streamerz ainda não viu nenhuma.
- As chaves dos dados do evento, como em Event.

### Quando

Quando o OBS informa que a cena de programa atual mudou, e a conexão e a cena passam nos filtros.

### Observações

- O filtro compara o nome da nova cena, então defina-o como a cena à qual você quer reagir.
