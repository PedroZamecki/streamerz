# Core / User Groups (gatilhos)

Gatilhos para grupos de usuários: um grupo é criado ou removido no app, ou uma ação o limpa ou muda quem está nele.

## Group Added

- Classe: gatilho
- Código: 32001
- Tipo: GroupAdded
- Categoria: Core/User Groups
- Requisitos: nada

Dispara quando um grupo de usuários é criado na lista de grupos do app.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo (nenhum: qualquer) | `groupId` | O ID do grupo a observar. Vazio observa todos. |

### Argumentos

- `group.id`: o ID do grupo.
- `group.name`: o nome do grupo.
- `group.bots`: se o grupo é de bots.

### Quando

Quando você adiciona um grupo na lista de grupos do app.

## Group Removed

- Classe: gatilho
- Código: 32002
- Tipo: GroupRemoved
- Categoria: Core/User Groups
- Requisitos: nada

Dispara quando um grupo de usuários é removido na lista de grupos do app.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo (nenhum: qualquer) | `groupId` | O ID do grupo a observar. Vazio observa todos. |

### Argumentos

- `group.id`: o ID do grupo.
- `group.name`: o nome do grupo.
- `group.bots`: se o grupo é de bots.

### Quando

Quando você remove um grupo na lista de grupos do app.

## Group Cleared

- Classe: gatilho
- Código: 32003
- Tipo: GroupCleared
- Categoria: Core/User Groups
- Requisitos: nada

Dispara quando uma subação Clear Users From Group roda em um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo (nenhum: qualquer) | `groupId` | O ID do grupo a observar. Vazio observa todos. |

### Argumentos

- `group.id`: o ID do grupo.
- `group.name`: o nome do grupo.
- `group.bots`: se o grupo é de bots.

### Quando

Cada vez que a subação Clear Users From Group roda em um grupo existente, mesmo que já estivesse vazio.

## Group Users Added

- Classe: gatilho
- Código: 32004
- Tipo: GroupUsersAdded
- Categoria: Core/User Groups
- Requisitos: nada

Dispara quando a subação Add User to Group coloca um usuário em um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo (nenhum: qualquer) | `groupId` | O ID do grupo a observar. Vazio observa todos. |

### Argumentos

- `group.id`, `group.name`, `group.bots`: o grupo, como em Group Added.
- `group.user.count`: quantos usuários foram adicionados.
- `group.user0.userId`, `group.user0.user`, `group.user0.userName`, `group.user0.userType`, `group.user0.isSubscribed`: o primeiro usuário. Os seguintes usam `group.user1.`, `group.user2.` e assim por diante.

### Quando

Quando a subação Add User to Group (na Twitch, no YouTube ou na Kick) adiciona um usuário que ainda não estava no grupo. Quem já estava não conta.

### Observações

- `userType` e `isSubscribed` ficam vazios para esses usuários, porque a subação não os passa.

## Group Users Removed

- Classe: gatilho
- Código: 32005
- Tipo: GroupUsersRemoved
- Categoria: Core/User Groups
- Requisitos: nada

Dispara quando a subação Remove User from Group tira um usuário de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Grupo (nenhum: qualquer) | `groupId` | O ID do grupo a observar. Vazio observa todos. |

### Argumentos

- `group.id`, `group.name`, `group.bots`: o grupo, como em Group Added.
- `group.user.count`: quantos usuários foram removidos.
- `group.user0.userId`, `group.user0.user`, `group.user0.userName`, `group.user0.userType`, `group.user0.isSubscribed`: o primeiro usuário. Os seguintes usam `group.user1.`, `group.user2.` e assim por diante.

### Quando

Quando a subação Remove User from Group (na Twitch, no YouTube ou na Kick) tira um usuário que estava no grupo. Quem não estava não conta.

### Observações

- `userType` e `isSubscribed` ficam vazios para esses usuários, como em Group Users Added.
