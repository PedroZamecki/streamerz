# Core / Sounds (gatilhos)

Gatilhos para os sons que o Streamerz toca com Play Sound e Play Sound From Folder. Só no Streamerz: o Streamer.bot não os tem.

## Sound Started

- Classe: gatilho
- Código: 99300
- Tipo: SoundStarted
- Categoria: Core/Sounds
- Requisitos: nada

Dispara quando um som começa a tocar.

### Campos

Nenhum.

### Argumentos

- `soundName`: o nome do som (vazio quando não tem).
- `soundFile`: o caminho completo do arquivo.
- `soundDevice`: a saída em que toca (vazio: a padrão).
- `soundLengthMs`: a duração em milissegundos, quando o arquivo informa.
- `actionName`: a ação que o tocou.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que Play Sound ou Play Sound From Folder começa um som.

### Observações

- Um som tocado por uma ação que este gatilho (ou Sound Ended) roda não dispara nenhum dos dois, então uma ação não se inicia sem parar.

## Sound Ended

- Classe: gatilho
- Código: 99301
- Tipo: SoundEnded
- Categoria: Core/Sounds
- Requisitos: nada

Dispara quando um som para de tocar, por qualquer motivo.

### Campos

Nenhum.

### Argumentos

- `soundName`, `soundFile`, `soundDevice`, `soundLengthMs` e `actionName`: como em Sound Started.
- `reason`: `finished` (tocou até o fim), `stopped` (uma subação de parar ou um fade para parar) ou `failed` (a saída sumiu ou o arquivo não pôde mais ser lido).
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Uma vez para cada som que começou, quando termina.

### Observações

- Um som que falha também informa o motivo no registro.

## Sound Device Changed

- Classe: gatilho
- Código: 99302
- Tipo: SoundDeviceChanged
- Categoria: Core/Sounds
- Requisitos: nada

Dispara quando uma saída de som aparece ou some: fones conectados, uma interface USB desligada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | Só esta saída, pelo nome (vazio: qualquer uma). |

### Argumentos

- `device`: o nome da saída, como Play Sound e Set Sound Device aceitam.
- `deviceName`: o nome que o sistema mostra para ela.
- `available`: `True` quando apareceu, `False` quando sumiu.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que o sistema avisa que uma saída foi adicionada ou removida. O Streamerz só ouve enquanto uma ação ativa tem este gatilho: no Linux pelo PulseAudio (`pactl subscribe`, que o PipeWire também responde), no Windows pelas notificações de dispositivo do sistema. Nada é perguntado nesse meio tempo.
