# Inputs & MIDI / MIDI Controller (gatilhos)

Gatilhos para controladores MIDI: notas, mudanças de controle e outras mensagens de um dispositivo.

## Midi Message

- Classe: gatilho
- Código: 15001
- Tipo: MidiMessage
- Categoria: Inputs & MIDI/MIDI Controller
- Requisitos: um dispositivo de entrada MIDI

Inicia as ações dele a cada mensagem de um dispositivo MIDI (uma tecla, um pad, um botão giratório). Toda entrada MIDI fica
aberta enquanto uma ação ativa usa este gatilho, e nenhuma fora disso: o Linux lê os dispositivos MIDI crus do
sistema (`/dev/snd/midiC*D*`), o Windows usa winmm.

### Quando

Roda a cada mensagem MIDI recebida que passa em todos os filtros definidos. Deixe os filtros vazios
(ou Canal em zero) para aceitar todas as mensagens de uma entrada aberta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Dispositivo | `device` | O nome do dispositivo. Vazio: qualquer dispositivo. |
| Comando | `commandCode` | `NoteOn`, `NoteOff`, `ControlChange`... Vazio: qualquer comando. |
| Canal | `channel` | 1 a 16. `0`: qualquer canal. |
| Nota ou controlador | `data1` | O número da nota ou do controlador. Vazio: qualquer um. |

### Argumentos

Os nomes do Streamer.bot (ele usa os do NAudio):

- `name`, `deviceName`: o dispositivo; `timestamp`: milissegundos desde que foi aberto.
- `commandCode` (`NoteOn`, `ControlChange`, `PitchWheelChange`...), `commandCodeNum` (144...), `channel`
  (1 a 16), `rawMessage` (a mensagem como 8 dígitos hexadecimais).
- Notas: `noteName` (`C4` para 48: a oitava é o número dividido por 12), `noteNumber`, `velocity`,
  `velocityNormal` (0 a 1).
- Controladores: `controllerName` (`Pan`, `MainVolume`... senão o número), `controllerNumber`, `value`,
  `valueNormal`.
- Troca de programa, aftertouch e pitch wheel: `value` e `valueNormal`.

### Observações

- O Streamer.bot guarda dispositivos e ouvintes de eventos "aprendidos" nas configurações de MIDI, e o gatilho dele os
  nomeia por ID. O Streamerz abre todas as entradas e o gatilho filtra por nome, comando, canal e nota,
  então um gatilho importado do Streamer.bot precisa ter os campos definidos de novo.
- Um dispositivo conectado depois é aberto quando as configurações mudam (ou no próximo início).
