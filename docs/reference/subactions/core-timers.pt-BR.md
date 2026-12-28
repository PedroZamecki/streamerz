# Core / Timers (subações)

Subações que ligam e desligam temporizadores.

## Set Timer State

- Classe: subação
- Código: 8
- Tipo: SetTimerState
- Categoria: Core/Timers
- Requisitos: nada

Liga, desliga ou alterna um temporizador.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Temporizador | `timerId` | O temporizador a mudar. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Os temporizadores são atualizados assim que a subação roda.
