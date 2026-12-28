# Core / Commands (subações)

Subações que ligam e desligam comandos de chat e leem o estado e os apelidos deles.

## Set Command State

- Classe: subação
- Código: 9
- Tipo: SetCommandState
- Categoria: Core/Commands
- Requisitos: nada

Liga, desliga ou alterna um comando.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comando | `commandId` | O comando a mudar. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

## Set Command Group State

- Classe: subação
- Código: 1010
- Tipo: SetCommandGroupState
- Categoria: Core/Commands
- Requisitos: nada

Liga, desliga ou alterna cada um dos comandos de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupName` | O nome do grupo de comandos. |
| Estado | `state` | Ativar, Desativar ou Alternar. |

### Argumentos

Nenhum valor definido.

## Get Commands

- Classe: subação
- Código: 1013
- Tipo: GetCommands
- Categoria: Core/Commands
- Requisitos: nada

Obtém os nomes dos comandos de um grupo, em um único texto.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupName` | O grupo a listar. Vazio lista todos os comandos. |
| Nome da variável | `variableName` | A variável que recebe os nomes. |
| Incluir todos os comandos | `includeAll` | Ligado: inclui os comandos que ficam fora das listas. |
| Só o primeiro apelido | `ignoreAliases` | Ligado: lista só o primeiro nome de cada comando. |
| Só os permitidos | `hasPermission` | Ligado: lista só os comandos que o usuário dos argumentos pode usar. |

### Argumentos

- A variável indicada por `variableName` guarda os nomes, em ordem e unidos com ", ".

### Observações

- Comandos desligados nunca são listados.
- Só os permitidos usa os argumentos de usuário, moderador, VIP e inscrito da ação para decidir.

## Get Command State

- Classe: subação
- Código: 1014
- Tipo: GetCommandState
- Categoria: Core/Commands
- Requisitos: nada

Informa se um comando está ligado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comando | `commandId` | O comando a verificar. |

### Argumentos

- `commandState`: verdadeiro quando o comando está ligado.

## Get Command Group State

- Classe: subação
- Código: 1015
- Tipo: GetCommandGroupState
- Categoria: Core/Commands
- Requisitos: nada

Informa se os comandos de um grupo estão ligados, desligados ou misturados.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo | `groupName` | O grupo de comandos. Vazio ou All abrange todos os comandos. |

### Argumentos

- `commandGroupState`: 0 quando todos os comandos estão desligados, 1 quando todos estão ligados, 2 quando há dos dois.
- `commandsEnabled`: os IDs dos comandos que estão ligados.
- `commandsDisabled`: os IDs dos comandos que estão desligados.
