# Core / Action Queues (subações)

Subações que mudam as filas de ações: pausam ou retomam uma fila, descartam as execuções que esperam nela e definem se ela bloqueia.

## Set Action Queue Pause State

- Classe: subação
- Código: 1001
- Tipo: SetActionQueuePauseState
- Categoria: Core/Action Queues
- Requisitos: nada

Pausa ou retoma uma fila de ações. Enquanto a fila está pausada, as execuções dela esperam e não começam.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fila (nenhuma: todas) | `actionQueueId` | O ID da fila. Deixe vazio para pausar ou retomar todas as filas. |
| Estado | `state` | Pausar (0) ou Retomar (1). |
| Esvaziar a fila | `clear` | Ligado: descarta as execuções que esperam na fila quando ela é pausada. |

### Argumentos

Nenhum valor definido.

### Observações

- Um ID de fila vazio vale para todas as filas, inclusive a padrão.

## Clear Action Queue

- Classe: subação
- Código: 1005
- Tipo: ClearActionQueue
- Categoria: Core/Action Queues
- Requisitos: nada

Descarta as execuções que esperam em uma fila de ações. As que já começaram não são afetadas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fila | `actionQueueId` | O ID da fila. |

### Argumentos

Nenhum valor definido.

### Observações

- A fila padrão tem o ID `00000000-0000-0000-0000-000000000000`.

## Set Action Queue Blocking State

- Classe: subação
- Código: 1022
- Tipo: SetActionQueueBlockingState
- Categoria: Core/Action Queues
- Requisitos: nada

Define se uma fila de ações bloqueia. Em uma fila que bloqueia, uma nova execução espera até a que está rodando terminar.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fila | `actionQueueId` | O ID da fila. |
| Estado | `state` | Bloqueante (0) ou Não bloqueante (1). |

### Argumentos

Nenhum valor definido.

### Observações

- O ID precisa ser de uma fila que existe. Um ID desconhecido não faz nada.
