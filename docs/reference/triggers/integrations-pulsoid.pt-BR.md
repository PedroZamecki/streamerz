# Integrations / Pulsoid (gatilhos)

Leituras de batimentos cardíacos do Pulsoid, o app que compartilha seus batimentos de um relógio ou pulseira.

## Heart Rate Pulse

- Classe: gatilho
- Código: 5001
- Tipo: PulsoidHeartRatePulse
- Categoria: Integrations/Pulsoid
- Requisitos: nada (ainda não implementado).

Pensado para disparar a cada nova leitura de batimentos do Pulsoid. O Streamerz ainda não o dispara.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `heartRate` | Os últimos batimentos por minuto (BPM). |

### Quando

Nunca. O Streamerz ainda não o dispara. No Streamer.bot, dispara cerca de uma vez por segundo enquanto o Pulsoid transmite.

### Observações

- O Streamerz ainda não dispara isto.
- Pode disparar a cada segundo, então mantenha a ação rápida ou coloque-a em uma fila que bloqueia.
