# YouTube / User (subações)

Subações sobre a conta do YouTube com que o Streamerz está configurado.

## Add Broadcaster Information

- Classe: subação
- Código: 4010
- Tipo: YouTubeAddBroadcasterInformation
- Categoria: YouTube/User
- Requisitos: nada (lê o que está configurado no Streamerz)

Acrescenta aos argumentos os dados do canal do streamer. Não chama nada no YouTube.

### Campos

Nenhum.

### Argumentos

- `broadcasterUserId`: o ID do canal do YouTube definido no Streamerz.
- `broadcasterUser` e `broadcasterUserName`: o nome do streamer. Só definidos quando há uma conta de streamer conectada.

### Observações

- Os argumentos de nome ficam de fora quando nenhuma conta de streamer está conectada.

## Get User Info for Target

- Classe: subação
- Código: 99662
- Tipo: YouTubeGetUserInfoForTarget
- Categoria: YouTube/User
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Entrega os valores do alvo (`targetUser`...) de um canal do YouTube. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

- `addTargetResult`: verdadeiro quando o canal foi encontrado.
- `targetUser`, `targetUserName`, `targetUserId`, `targetUserType`: quem é.
- `targetDescription`, `targetUserProfileImageUrl`, `targetCreatedAt`, `targetSubscriberCount`, `targetVideoCount`: o canal da pessoa.

## Add Random Users

- Classe: subação
- Código: 99663
- Tipo: YouTubeAddRandomUsers
- Categoria: YouTube/User
- Requisitos: nada: usa o que o chat do YouTube viu nesta sessão

Sorteia pessoas entre as que escreveram no YouTube nesta sessão. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quantos | `count` | Quantas, pelo menos 1. |

### Argumentos

- `randomUsersCount`: quantas foram sorteadas.
- `randomUser0`, `randomUserName0`, `randomUserId0`, `randomUserType0` e assim por diante para cada uma.
