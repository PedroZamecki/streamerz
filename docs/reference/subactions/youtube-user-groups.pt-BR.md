# YouTube / User Groups (subações)

Subações que adicionam usuários do YouTube a um grupo, removem ou verificam se estão nele. Os grupos ficam no Streamerz, não no YouTube.

## Add User To Group

- Classe: subação
- Código: 4005
- Tipo: YouTubeAddUserToGroup
- Categoria: YouTube/User Groups
- Requisitos: nada

Adiciona um usuário a um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O ID do canal do YouTube do usuário (começa com `UC`). Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo ou o ID dele. O nome é comparado sem diferenciar maiúsculas. |

### Argumentos

- `addResult`: verdadeiro quando o grupo foi encontrado.

### Observações

- O Streamerz não consulta nomes do YouTube. O valor é guardado como digitado, então use o ID do canal para o grupo reconhecer o usuário depois.

## Remove User from Group

- Classe: subação
- Código: 4006
- Tipo: YouTubeRemoveUserFromGroup
- Categoria: YouTube/User Groups
- Requisitos: nada

Remove um usuário de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O ID do canal do YouTube do usuário (começa com `UC`). Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo ou o ID dele. O nome é comparado sem diferenciar maiúsculas. |

### Argumentos

- `removeResult`: verdadeiro quando o grupo foi encontrado.

### Observações

- O Streamerz não consulta nomes do YouTube. O valor é guardado como digitado, então use o ID do canal para o grupo reconhecer o usuário depois.

## User In Group

- Classe: subação
- Código: 4007
- Tipo: YouTubeUserInGroup
- Categoria: YouTube/User Groups
- Requisitos: nada

Verifica se um usuário está em um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O ID do canal do YouTube do usuário (começa com `UC`). Um `@` no começo é removido. |
| Nome do grupo | `groupName` | O nome do grupo ou o ID dele. O nome é comparado sem diferenciar maiúsculas. |

### Argumentos

- `inGroup`: verdadeiro ou falso.
- Quando o usuário está no grupo: `foundUser`, `foundUserName` e `foundUserId` (o valor como digitado) e `foundUserType` igual a `youtube`.

### Observações

- O Streamerz não consulta nomes do YouTube. O valor é comparado como digitado, então use o ID do canal.
