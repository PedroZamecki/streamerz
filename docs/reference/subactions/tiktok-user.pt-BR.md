# TikTok / User (subações)

Sorteia e consulta espectadores do TikTok entre os que escreveram nesta sessão.

## Add Random Users

- Classe: subação
- Código: 99453
- Tipo: TikTokAddRandomUsers
- Categoria: TikTok/User
- Requisitos: nada: usa o que o chat do TikTok viu nesta sessão

Sorteia pessoas entre as que escreveram no TikTok nesta sessão. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quantos | `count` | Quantas, pelo menos 1. |

### Argumentos

- `randomUsersCount`: quantas foram sorteadas.
- `randomUser0`, `randomUserName0`, `randomUserId0`, `randomUserType0` e assim por diante para cada uma.

## Get User Info for Target

- Classe: subação
- Código: 99454
- Tipo: TikTokGetUserInfoForTarget
- Categoria: TikTok/User
- Requisitos: nada: usa o que o chat do TikTok viu nesta sessão

Entrega o que o chat do TikTok sabe de alguém, como valores do alvo. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

- `addTargetResult`: verdadeiro quando a pessoa escreveu nesta sessão.
- `targetUser`, `targetUserName`, `targetUserId`, `targetUserType`: quem é.
- `targetUserProfileImageUrl`, `targetIsSubscribed`, `targetIsModerator`, `targetMessageCount`: o que o chat viu.
