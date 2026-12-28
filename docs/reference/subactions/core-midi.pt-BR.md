# Core / MIDI (subações)

Envia mensagens MIDI para um dispositivo MIDI.

## Note On

- Classe: subação
- Código: 9001
- Tipo: MidiOutNoteOn
- Categoria: Core/MIDI
- Requisitos: nada

Monta uma mensagem MIDI Note On com canal, nota, velocidade e duração. O nome do dispositivo é preenchido com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | Texto. O nome do dispositivo MIDI. |
| Nome | `name` | Texto. Um rótulo. |
| Enviar Note Off | `sendNoteOff` | Ligado ou desligado. Se um Note Off vem em seguida. |
| Canal | `channel` | Número inteiro. |
| Nota | `note` | Número inteiro. |
| Velocidade | `velocity` | Número inteiro. |
| Duração (ms) | `duration` | Número inteiro. Quanto tempo a nota dura. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviada para a saída MIDI indicada em Dispositivo (sem diferenciar maiúsculas; vazio: a primeira). Um dispositivo ausente é um
  aviso no registro.
- Com Enviar Note Off ligado, um Note Off vem depois da duração (a ação não espera por ele).
- O canal vai de 1 a 16.

## Control Change

- Classe: subação
- Código: 9002
- Tipo: MidiOutControlChange
- Categoria: Core/MIDI
- Requisitos: nada

Monta uma mensagem MIDI Control Change com canal, controlador e valor. O nome do dispositivo é preenchido com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | Texto. O nome do dispositivo MIDI. |
| Nome | `name` | Texto. Um rótulo. |
| Canal | `channel` | Número inteiro. |
| Controle | `controller` | Número inteiro. |
| Valor | `value` | Número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviada para a saída MIDI indicada em Dispositivo (sem diferenciar maiúsculas; vazio: a primeira). O canal vai de 1 a 16.

## Generic Event

- Classe: subação
- Código: 9003
- Tipo: MidiOutGeneric
- Categoria: Core/MIDI
- Requisitos: nada

Monta uma mensagem MIDI a partir de um nome de comando, um canal e dois valores de dados. O nome do dispositivo e o comando são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | Texto. O nome do dispositivo MIDI. |
| Nome | `name` | Texto. Um rótulo. |
| Comando | `command` | Texto. Por exemplo, `PitchBend`. |
| Canal | `channel` | Número inteiro. |
| Dado 1 | `data1` | Número inteiro. |
| Dado 2 | `data2` | Número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Enviada para a saída MIDI indicada em Dispositivo (sem diferenciar maiúsculas; vazio: a primeira). O canal vai de 1 a 16.
