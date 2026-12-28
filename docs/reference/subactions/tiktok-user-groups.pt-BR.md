# TikTok / User Groups (subações)

Coloca espectadores do TikTok em grupos de usuários, pelo nome com que o chat os viu.

## Add User to Group

- Classe: subação
- Código: 99450
- Tipo: TikTokAddUserToGroup
- Categoria: TikTok/User Groups
- Requisitos: nada: usa o que o chat do TikTok viu nesta sessão

Adiciona um usuário do TikTok a um grupo de usuários, pelo nome com que o chat o viu. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Grupo de usuários | `groupName` | O grupo de usuários, escolhido pelo nome. |

### Argumentos

- `addResult`: verdadeiro quando o grupo existe.

## Remove User from Group

- Classe: subação
- Código: 99451
- Tipo: TikTokRemoveUserFromGroup
- Categoria: TikTok/User Groups
- Requisitos: nada: usa o que o chat do TikTok viu nesta sessão

Tira um usuário do TikTok de um grupo de usuários. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Grupo de usuários | `groupName` | O grupo de usuários, escolhido pelo nome. |

### Argumentos

- `removeResult`: verdadeiro quando o grupo existe.

## User in Group

- Classe: subação
- Código: 99452
- Tipo: TikTokUserInGroup
- Categoria: TikTok/User Groups
- Requisitos: nada: usa o que o chat do TikTok viu nesta sessão

Diz se um usuário do TikTok está em um grupo de usuários. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Grupo de usuários | `groupName` | O grupo de usuários, escolhido pelo nome. |

### Argumentos

- `inGroup`: verdadeiro quando está.
- `foundUser`, `foundUserName`, `foundUserId`, `foundUserType`: quem foi encontrado.
