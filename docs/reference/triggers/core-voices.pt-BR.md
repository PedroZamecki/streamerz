# Core / Voices (gatilhos)

Gatilhos para as falas do Speak (veja [Vozes](../../VOICES.pt-BR.md)). Só no Streamerz.

## Speech Started

- Classe: gatilho
- Código: 99320
- Tipo: SpeechStarted
- Categoria: Core/Voices
- Requisitos: nada

Dispara quando uma fala começa a ser dita.

### Campos

Nenhum.

### Argumentos

- `text`: o que é dito, já filtrado.
- `voice`: a voz.
- `user`: o espectador de quem é a mensagem, quando há um.
- `speechDurationMs`: a duração dele.
- `actionName`: a ação que pediu a fala.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que chega a vez de um Speak e a voz já gerou a fala.

## Speech Ended

- Classe: gatilho
- Código: 99321
- Tipo: SpeechEnded
- Categoria: Core/Voices
- Requisitos: nada

Dispara quando uma fala termina, por qualquer motivo.

### Campos

Nenhum.

### Argumentos

- O mesmo de Speech Started, além de `reason`: `finished`, `stopped`, `skipped` ou `failed`.

### Quando

Quando a fala foi dita, parada, tirada da fila ou não pôde ser gerada.

### Observações

- Uma fala pedida por uma ação que um desses gatilhos rodou não dispara nenhum deles, então a fala não se inicia sem parar.
