# File & Process / Process Monitor (gatilhos)

Outros programas abrindo e fechando neste computador. A lista de processos é comparada a cada 2 segundos,
e só enquanto uma ação ativa usa um destes gatilhos: fora disso, nada roda. (Nenhum sistema oferece um
evento sem privilégios para isso; o observador do próprio Streamer.bot também consulta o Windows.) Os argumentos são os
que o Streamer.bot documenta.

## Started

- Classe: gatilho
- Código: 703
- Tipo: ProcessStarted
- Categoria: File & Process/Process Monitor
- Requisitos: nada

Inicia as ações dele quando um programa abre. O nome é comparado sem diferenciar maiúsculas, com ou sem `.exe`; um nome vazio corresponde
a qualquer programa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do processo | `processName` | O nome do programa, como `obs64` ou `obs64.exe`. Vazio corresponde a qualquer programa. |

### Argumentos

- `name`: o nome do programa sem `.exe` (`obs64`).
- `executable`: o nome do arquivo (`obs64.exe`).
- `path`: a pasta de onde ele roda; `fullPath`: o caminho completo do executável (vazio quando o sistema não informa).
- `processId`, `parentProcessId`: o ID dele e o do programa que o abriu (como texto).
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/Processes`) e `eventSource` (`processes`).

### Quando

Em até 2 segundos depois que acontece.

## Stopped

- Classe: gatilho
- Código: 704
- Tipo: ProcessStopped
- Categoria: File & Process/Process Monitor
- Requisitos: nada

Inicia as ações dele quando um programa fecha. O nome é comparado sem diferenciar maiúsculas, com ou sem `.exe`; um nome vazio corresponde
a qualquer programa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do processo | `processName` | O nome do programa, como `obs64` ou `obs64.exe`. Vazio corresponde a qualquer programa. |

### Argumentos

- `name`: o nome do programa sem `.exe` (`obs64`).
- `executable`: o nome do arquivo (`obs64.exe`).
- `path`: a pasta de onde ele roda; `fullPath`: o caminho completo do executável (vazio quando o sistema não informa).
- `processId`, `parentProcessId`: o ID dele e o do programa que o abriu (como texto).
- Além de `triggerId`, `triggerName`, `triggerCategory` (`Core/Processes`) e `eventSource` (`processes`).

### Quando

Em até 2 segundos depois que acontece.
