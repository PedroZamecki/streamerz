# Core / Triggers (subações)

Subações que ligam ou desligam outros gatilhos e que disparam o gatilho Custom.

## Set Trigger State

- Classe: subação
- Código: 1033
- Tipo: SetTriggerState
- Categoria: Core/Triggers
- Requisitos: nada

Ativa, desativa ou alterna um gatilho de uma ação. O gatilho é encontrado pelo ID dentro da ação informada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | O ID da ação que tem o gatilho. |
| Gatilho | `triggerId` | O ID do gatilho dentro dessa ação. |
| Estado | `state` | Ativar (0), Desativar (1) ou Alternar (2). |

### Argumentos

Nenhum valor definido.

### Observações

- Não faz nada quando a ação ou o gatilho não é encontrado.

## Custom Event Trigger

- Classe: subação
- Código: 1034
- Tipo: CustomEventTrigger
- Categoria: Core/Triggers
- Requisitos: nada

Dispara o gatilho Custom com um nome de evento. Ações com um gatilho Custom rodam quando o nome do evento delas está vazio ou é igual a este.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do evento | `eventName` | O nome do evento. As variáveis dele são preenchidas. |
| Enviar os argumentos | `useArgs` | Ligado: os argumentos desta execução são enviados com o evento. |

### Argumentos

Nenhum valor definido.
