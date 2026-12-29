# Core / Actions (subações)

Subações que executam outras ações e ligam ou desligam ações e suas subações.

## Run Action

- Classe: subação
- Código: 4
- Tipo: Action
- Categoria: Core/Actions
- Requisitos: nada

Executa outra ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | A ação a executar. |
| Rodar na hora | `runImmedately` | Ligado: executa as subações da ação agora. Desligado: coloca a ação na fila dela. |

### Argumentos

Nenhum valor definido.

### Observações

- Com Rodar na hora desligado, a ação espera na fila dela e roda com os argumentos desta ação.

## Set Action State

- Classe: subação
- Código: 1004
- Tipo: SetActionState
- Categoria: Core/Actions
- Requisitos: nada

Liga, desliga ou alterna uma ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | A ação a mudar. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

## Set Action Group State

- Classe: subação
- Código: 1011
- Tipo: SetActionGroupState
- Categoria: Core/Actions
- Requisitos: nada

Liga, desliga ou alterna cada uma das ações de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupName` | O nome do grupo de ações. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

## Get Action State

- Classe: subação
- Código: 1016
- Tipo: GetActionState
- Categoria: Core/Actions
- Requisitos: nada

Informa se uma ação está ligada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | A ação a verificar. |

### Argumentos

- `actionState`: verdadeiro quando a ação está ligada. Falso quando está desligada ou não foi encontrada.

## Get Action Group State

- Classe: subação
- Código: 1017
- Tipo: GetActionGroupState
- Categoria: Core/Actions
- Requisitos: nada

Informa se as ações de um grupo estão ligadas, desligadas ou misturadas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupName` | O nome do grupo de ações. |

### Argumentos

- `actionGroupState`: 0 quando todas as ações estão desligadas, 1 quando todas estão ligadas, 2 quando há das duas.
- `actionsEnabled`: os IDs das ações que estão ligadas.
- `actionsDisabled`: os IDs das ações que estão desligadas.

## Set Sub-Action State

- Classe: subação
- Código: 1028
- Tipo: SetSubActionState
- Categoria: Core/Actions
- Requisitos: nada

Liga, desliga ou alterna uma subação de uma ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | A ação que contém a subação. |
| Sub-ação | `subActionId` | A subação a mudar, dentro dessa ação. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

## Set Sub-Action Weight

- Classe: subação
- Código: 1038
- Tipo: SetSubActionWeight
- Categoria: Core/Actions
- Requisitos: nada

Define o peso de uma subação. O peso decide com que frequência ela é sorteada quando o grupo ou a ação roda em ordem aleatória.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ação | `actionId` | A ação que contém a subação. |
| Sub-ação | `subActionId` | A subação a mudar, dentro dessa ação. |
| Peso | `weight` | O novo peso, como número. |

### Argumentos

Nenhum valor definido.
