# Twitch / User (subações)

Consultar usuários e times da Twitch, sortear gente do chat e ler os dados do próprio streamer.

## Add Broadcaster Information

- Classe: subação
- Código: 21
- Tipo: TwitchAddBroadcasterInformation
- Categoria: Twitch/User
- Requisitos: um login na Twitch

Acrescenta aos argumentos os dados do streamer, o canal conectado.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`: o nome de exibição.
- `broadcastUserName`: o login.
- `broadcastUserId`: o ID de usuário da Twitch.
- `broadcastUserType`: `twitch`.
- `broadcastIsAffiliate`, `broadcastIsPartner`: verdadeiros quando o streamer é afiliado ou parceiro.
- `broadcasterProfileUrl`, `broadcasterOfflineUrl`: as URLs da foto de perfil e da imagem de offline.
- `broadcasterCreatedAt`: quando a conta foi criada.
- `broadcasterDescription`: a descrição da conta.

### Observações

- Nada é acrescentado quando nenhum streamer está conectado.

## Add Random Users

- Classe: subação
- Código: 22
- Tipo: TwitchAddRandomUsers
- Categoria: Twitch/User
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Sorteia pessoas do chat e as acrescenta aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Só usuários presentes | `present` | Ligado: só os usuários que estão no chat agora. |
| Quantos | `count` | Quantos usuários sortear. Menos que 1 sorteia um. |
| Incluir de | `includeFrom` | De onde vêm os usuários. |
| Grupos | `groups` | Os grupos de onde sortear, um por linha. |

### Argumentos

Para cada usuário sorteado, contando a partir de 0:

- `randomUser0`, `randomUser1`...: o nome de exibição.
- `randomUserName0`...: o login.
- `randomUserId0`...: o ID de usuário da Twitch.
- `randomUserType0`...: `twitch`.
- `randomUsersAdded`: quantos usuários foram sorteados.

### Observações

- O Streamerz sorteia entre os do chat que a Twitch lista, até 1000. `present`, `includeFrom` e `groups` são guardados, mas ainda não são lidos.
- Quando o chat tem menos gente que `count`, só os que estão lá são sorteados.

## Get User Info for Target

- Classe: subação
- Código: 50
- Tipo: AddTargetInfo
- Categoria: Twitch/User
- Requisitos: um login na Twitch. As verificações de inscrição, moderador e VIP precisam do login do dono do canal (veja Observações).

Consulta um usuário da Twitch pelo login e acrescenta os dados dele aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `addTargetResult`: verdadeiro quando o usuário foi encontrado, senão falso.
- `targetUser`, `targetUserName`, `targetUserId`, `targetUserType`: o nome de exibição, o login, o ID de usuário da Twitch e `twitch`.
- `targetDescription`, `targetDescriptionEscaped`: a descrição da conta, simples e escapada para uma URL ou mensagem de chat.
- `targetUserProfileImageUrl`, `targetUserProfileImageUrlEscaped`: a URL da foto de perfil, simples e codificada.
- `targetIsAffiliate`, `targetIsPartner`: verdadeiros quando o usuário é afiliado ou parceiro.
- `createdAt`: quando a conta foi criada. `accountAge`: a idade em dias.
- `targetIsSubscribed`, `targetSubscriptionTier`: se o usuário é inscrito no canal e o nível.
- `targetIsModerator`, `targetIsVip`: se o usuário é moderador ou VIP do canal.
- `targetChannelTitle`, `game`, `gameId`: o título da live e o jogo do canal do usuário.
- `tagCount`, `tag0`..., `tagsDelimited`, `tags`: as tags do canal do usuário.
- `isFollowing`: se o usuário segue o canal.
- `followUser`, `followUserName`, `followUserId`: o nome, o login e o ID do seguidor, quando segue.
- `followAgeLong`, `followAgeShort`, `followAgeDays`, `followAgeMinutes`, `followAgeSeconds`: há quanto tempo segue. `followAge.years`, `followAge.months`, `followAge.days`, `followAge.hours`, `followAge.minutes` e `followAge.seconds` têm as partes.

### Observações

- Um `@` no começo do login é removido.
- As verificações de inscrição, moderador e VIP precisam do login do dono do canal. Sem ele, o Streamerz não pergunta à Twitch, e esses argumentos voltam falsos.

## Get Team Info for Target

- Classe: subação
- Código: 52
- Tipo: AddTeamInfo
- Categoria: Twitch/User
- Requisitos: um login na Twitch

Consulta os times da Twitch em que um usuário está e os acrescenta aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `_jsonTeamData`: os times em JSON cru.
- Para cada time, contando a partir de 0: `teamId0`..., `teamName0`..., `teamDisplayName0`..., `teamBackgroundUrl0`..., `teamBannerUrl0`...

### Observações

- Um `@` no começo do login é removido.

## Add Present User

- Classe: subação
- Código: 550
- Tipo: TwitchAddPresentUser
- Categoria: Twitch/User
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Pega a pessoa em uma posição da lista de quem está no chat agora e acrescenta esse usuário aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Posição do usuário | `userIndex` | A posição na lista, começando em 0. |

### Argumentos

- `presentUsersCount`: quantas pessoas do chat a Twitch lista.
- `presentUser`, `presentUserName`, `presentUserId`: o nome de exibição, o login e o ID de usuário da Twitch da pessoa nessa posição.
- `presentUserType`: `twitch`.

### Observações

- A posição começa em 0. Quando não é um número, a primeira pessoa é escolhida.
- Quando não há ninguém nessa posição, só `presentUsersCount` é definido.
