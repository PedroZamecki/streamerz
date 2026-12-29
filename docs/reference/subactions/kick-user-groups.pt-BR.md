# Kick / User Groups (subações)

Adiciona, remove e verifica usuários nos grupos guardados no Streamerz.

## Add User To Group

- Classe: subação
- Código: 35020
- Tipo: KickAddUserToGroup
- Categoria: Kick/User Groups
- Requisitos: nada

Adiciona um usuário da Kick a um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo. O ID do grupo também funciona. |

### Argumentos

- `addResult`: verdadeiro quando o grupo existe.

### Observações

- Os grupos são os que o Streamerz guarda, compartilhados por todas as plataformas. Não são os da própria Kick.
- Um usuário é guardado pelo ID da Kick quando o ID pode ser consultado, senão pelo login.

## Remove User from Group

- Classe: subação
- Código: 35021
- Tipo: KickRemoveUserFromGroup
- Categoria: Kick/User Groups
- Requisitos: nada

Remove um usuário da Kick de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo. O ID do grupo também funciona. |

### Argumentos

- `removeResult`: verdadeiro quando o grupo existe.

### Observações

- Os grupos são os que o Streamerz guarda, compartilhados por todas as plataformas. Não são os da própria Kick.
- O usuário é encontrado como em Add User To Group: pelo ID da Kick quando ele pode ser consultado, senão pelo login.

## User In Group

- Classe: subação
- Código: 35022
- Tipo: KickUserInGroup
- Categoria: Kick/User Groups
- Requisitos: nada

Verifica se um usuário da Kick está em um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo. O ID do grupo também funciona. |

### Argumentos

- `inGroup`: verdadeiro quando o usuário está no grupo.
- `foundUser` e `foundUserName`: o login, definidos quando o usuário está no grupo.
- `foundUserId`: o ID do usuário, definido quando ele está no grupo.
- `foundUserType`: `kick`, definido quando o usuário está no grupo.

### Observações

- Os grupos são os que o Streamerz guarda, compartilhados por todas as plataformas. Não são os da própria Kick.
