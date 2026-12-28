# Twitch / Followers (subações)

Subações que leem da Twitch os dados de seguidores do canal ou de um usuário.

## Get Follow Age Info for Target

- Classe: subação
- Código: 51
- Tipo: AddFollowAgeInfo
- Categoria: Twitch/Followers
- Requisitos: um login de streamer na Twitch

Consulta quando um usuário começou a seguir o canal e acrescenta o tempo aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O usuário a consultar. Um `@` no começo é removido. As variáveis são preenchidas primeiro. |

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `isFollowing` | Verdadeiro quando o usuário segue o canal. Falso caso contrário. |
| `followUser`, `followUserName`, `followUserId` | O nome de exibição, o login e o ID do usuário. |
| `followDate` | A data em que o usuário seguiu, como texto. |
| `followAgeLong`, `followAgeShort` | Há quanto tempo segue, em texto longo e curto. |
| `followAgeDays`, `followAgeMinutes`, `followAgeSeconds` | Há quanto tempo segue, em dias, minutos e segundos. |

### Observações

- Se o usuário não é encontrado ou a Twitch não responde, os argumentos ficam como estão, com `isFollowing` falso.
- Nada é consultado até a Twitch estar configurada.

## Get Follower Count

- Classe: subação
- Código: 506
- Tipo: TwitchGetFollowerCount
- Categoria: Twitch/Followers
- Requisitos: um login de streamer na Twitch

Lê o número total de seguidores do canal.

### Campos

Nenhum.

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `totalFollowers` | O número de seguidores. Só é definido quando a Twitch responde. |

## Get Latest Follower

- Classe: subação
- Código: 507
- Tipo: TwitchGetLatestFollower
- Categoria: Twitch/Followers
- Requisitos: um login de streamer na Twitch

Lê da Twitch os dados de seguidores do canal.

### Campos

Nenhum.

### Argumentos

| Tecla | Conteúdo |
| --- | --- |
| `totalFollowers` | O número de seguidores. Só é definido quando a Twitch responde. |
| `latestFollower.user`, `latestFollower.userName`, `latestFollower.userId` | Quem seguiu por último: nome de exibição, login e ID. |
| `latestFollower.followedAt` | Quando seguiu (ISO 8601). |
