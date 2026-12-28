# Kick / User (subações)

Consulta canais e usuários da Kick e sorteia pessoas do chat.

## Add Broadcaster Information

- Classe: subação
- Código: 35010
- Tipo: KickAddBroadcasterInformation
- Categoria: Kick/User
- Requisitos: nada

Acrescenta o nome, o link do perfil e o ID do canal da Kick do streamer para as subações seguintes.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`: o nome do canal, como definido no Streamerz.
- `broadcastUserName`: o nome do canal em minúsculas.
- `broadcastUserType`: `kick`.
- `broadcasterProfileUrl`: o link do canal na Kick.
- `broadcastUserId`: o ID do canal. Quando não pode ser consultado, usa o nome do canal.

### Observações

- O ID só é consultado na Kick quando o Streamerz está conectado à Kick.

## Get User Info for Target

- Classe: subação
- Código: 35011
- Tipo: KickAddTargetInfo
- Categoria: Kick/User
- Requisitos: um login de streamer na Kick (a consulta é feita como streamer)

Consulta um canal da Kick pelo login e acrescenta os dados dele para as subações seguintes.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do canal. Um `@` no começo é removido. |

### Argumentos

- `addTargetResult`: verdadeiro quando o canal foi encontrado.
- `targetUser` e `targetUserName`: o slug do canal.
- `targetUserId`: o ID do streamer do canal.
- `targetUserType`: `kick`.
- `targetDescription` e `targetDescriptionEscaped`: a descrição do canal, simples e escapada.
- `targetChannelTitle`: o título da live.
- `game` e `gameId`: o nome e o ID da categoria.
- `tagCount`, `tag0`, `tag1`...: as tags da live, um argumento cada.
- `tagsDelimited`: as tags unidas por vírgulas.
- `tags`: a lista de tags.

### Observações

- O login é convertido para minúsculas. Quando o canal não é encontrado ou a consulta falha, `addTargetResult` é falso e um erro é registrado.

## Add Random Users

- Classe: subação
- Código: 35012
- Tipo: KickAddRandomUsers
- Categoria: Kick/User
- Requisitos: nada

Sorteia usuários para as subações seguintes. A Kick não dá uma lista de quem está no chat, então o sorteio é entre as pessoas que escreveram nesta sessão.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Só usuários presentes | `present` | Ligado ou desligado. |
| Quantos | `count` | Quantos usuários sortear, um número inteiro. Pelo menos 1. |
| Incluir de | `includeFrom` | Um número inteiro. |
| Grupos (um por linha) | `groups` | Uma lista de nomes de grupos, um por linha. |

### Argumentos

- `randomUser0`, `randomUser1`...: os nomes dos usuários sorteados.
- `randomUserName0`...: os nomes em minúsculas.
- `randomUserId0`...: os IDs dos usuários.
- `randomUserType0`...: `kick`.
- `randomUsersCount`: quantos usuários foram sorteados. Pode ser menor que Quantidade quando menos pessoas escreveram.

### Observações

- Por enquanto só Quantidade é usada. Só usuários presentes, Incluir de e Grupos são salvos, mas ainda não lidos.
