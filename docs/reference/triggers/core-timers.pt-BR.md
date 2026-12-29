# Core / Timers (gatilhos)

Gatilhos que rodam em um intervalo definido. Os temporizadores são configurados na página Temporizadores.

## Timed Action

- Classe: gatilho
- Código: 701
- Tipo: TimedAction
- Categoria: Core/Timers
- Requisitos: nada

Dispara em um intervalo. Um temporizador tem um intervalo em segundos, um intervalo superior opcional para uma espera aleatória, um número opcional de linhas de chat que espera e uma opção de repetir.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Temporizador | `timerId` | O temporizador que dispara. Os outros não iniciam as ações deste gatilho. |

### Argumentos

- `timerId`: o ID do temporizador.
- `timerName`: o nome do temporizador.
- `counter`: quantas vezes o temporizador disparou, contando esta.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada vez que a espera do temporizador acaba. Se ele espera linhas de chat, só dispara depois que entrarem linhas suficientes desde a última vez. Temporizadores só rodam enquanto estão ativos.

### Observações

- Um temporizador que não repete dispara uma vez e se desliga.
- Com intervalo aleatório, cada espera é sorteada entre o intervalo e o intervalo superior.
- Os temporizadores começam com o Streamerz. Mudar os temporizadores reinicia todos.
