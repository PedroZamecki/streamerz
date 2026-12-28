# Twitch / User Groups (subações)

Grupos de usuários: listas nomeadas de usuários guardadas pelo Streamerz. Um grupo pode ter usuários da Twitch, do YouTube e da Kick.

## Add User To Group

- Classe: subação
- Código: 553
- Tipo: TwitchAddUserToGroup
- Categoria: Twitch/User Groups
- Requisitos: um login na Twitch, para consultar o ID do usuário (um número dispensa a consulta)

Adiciona um usuário a um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | Um login da Twitch (um `@` no começo é removido). |
| Grupo | `groupName` | O nome ou o ID de um grupo no Streamerz. |

### Argumentos

- `addResult`: verdadeiro quando o grupo foi encontrado e o usuário foi adicionado, falso caso contrário.

### Observações

- Os grupos ficam no Streamerz, não na Twitch.
- Quando o grupo não existe, nada muda.

## Remove User from Group

- Classe: subação
- Código: 554
- Tipo: TwitchRemoveUserFromGroup
- Categoria: Twitch/User Groups
- Requisitos: um login na Twitch, para consultar o ID do usuário (um número dispensa a consulta)

Remove um usuário de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | Um login da Twitch (um `@` no começo é removido). |
| Grupo | `groupName` | O nome ou o ID de um grupo no Streamerz. |

### Argumentos

- `removeResult`: verdadeiro quando o grupo foi encontrado, falso caso contrário.

### Observações

- Os grupos ficam no Streamerz, não na Twitch.
- Quando o grupo não existe, nada muda.

## User In Group

- Classe: subação
- Código: 558
- Tipo: TwitchUserInGroup
- Categoria: Twitch/User Groups
- Requisitos: um login na Twitch, para consultar o ID do usuário (um número dispensa a consulta)

Verifica se um usuário está em um grupo. Não muda o grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | Um login da Twitch (um `@` no começo é removido). |
| Grupo | `groupName` | O nome ou o ID de um grupo no Streamerz. |

### Argumentos

- `inGroup`: verdadeiro quando o usuário está no grupo, falso caso contrário.
- Quando o usuário está no grupo, também `foundUser`, `foundUserName` (o login), `foundUserId` e `foundUserType` (`twitch`).

### Observações

- Os grupos ficam no Streamerz, não na Twitch.
