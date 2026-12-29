# Integrations / HypeRate (gatilhos)

Leituras de batimentos cardíacos e eventos do HypeRate.io, o serviço que mostra seus batimentos na live.

## Heart Rate Pulse

- Classe: gatilho
- Código: 6001
- Tipo: HypeRateHeartRatePulse
- Categoria: Integrations/HypeRate
- Requisitos: nada (ainda não implementado).

Pensado para disparar a cada nova leitura de batimentos do HypeRate. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `heartRate` | Os últimos batimentos por minuto (BPM). |

### Quando

Nunca. O Streamerz ainda não o dispara. No Streamer.bot, dispara cerca de uma vez por segundo enquanto o HypeRate transmite.

### Observações

- O Streamerz ainda não dispara isto.
- Pode disparar a cada segundo, então mantenha a ação rápida ou coloque-a em uma fila que bloqueia.

## Twitch Clip Created

- Classe: gatilho
- Código: 6002
- Tipo: HypeRateTwitchClipCreated
- Categoria: Integrations/HypeRate
- Requisitos: nada (ainda não implementado).

Pensado para disparar quando o próprio HypeRate cria um clipe no seu canal da Twitch (o recurso de clipes dele). Não é um clipe que você fez nem um gatilho da Twitch. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `clipUrl` | O endereço do clipe que o HypeRate criou na Twitch. |

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.
- Para criar um clipe a partir de uma ação, use a subação Twitch Create Clip.

## Connected

- Classe: gatilho
- Código: 6003
- Tipo: HypeRateConnected
- Categoria: Integrations/HypeRate
- Requisitos: nada (ainda não implementado).

Pensado para disparar quando a conexão com o HypeRate é feita. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.

## Disconnected

- Classe: gatilho
- Código: 6004
- Tipo: HypeRateDisconnected
- Categoria: Integrations/HypeRate
- Requisitos: nada (ainda não implementado).

Pensado para disparar quando a conexão com o HypeRate é perdida ou fechada. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto.
