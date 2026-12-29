# Kick / Channel & Stream (gatilhos)

Gatilhos do canal da Kick: o login do streamer, a live entrando e saindo do ar, título e categoria, espectadores, seguidas, renovações, castigos e Kicks presenteados.

## Broadcaster Authenticated

- Classe: gatilho
- Código: 35001
- Tipo: KickBroadcasterAuthenticated
- Categoria: Kick/Channel & Stream
- Requisitos: um login na Kick (a conta do streamer) e a Kick conectada

Dispara quando o chat da Kick conecta, com um login na Kick definido.

### Campos

Nenhum.

### Argumentos

- `user`: o nome da conta do streamer.
- `userName`: o nome da conta do streamer em minúsculas.
- `userId`: o ID de usuário da Kick da conta do streamer.
- `userType`: `kick`.

### Quando

Cada vez que o chat da Kick conecta com um login na Kick definido. Nada dispara quando não há login.

## Present Viewers

- Classe: gatilho
- Código: 35009
- Tipo: KickPresentViewers
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada, com a live no ar

Dispara com a lista de pessoas que escreveram recentemente.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer, da conta da Kick ou do canal.
- `title`, `status`, `categoryId`, `categoryName`, `categoryThumbnail`, `category.id`, `category.name`, `category.thumbnail`, `startedAt`: o título e a categoria da live.
- `viewerCount`, `viewers`: a contagem de espectadores quando a verificação rodou.
- `users`: uma lista de quem escreveu nos últimos 10 minutos. Cada um tem `userId`, `userName` e `user`.
- `isLive`: `true`.
- `isTest`: `false`.

### Quando

Cerca de um minuto depois que a Kick conecta, depois a cada 5 minutos enquanto a live está no ar. O Streamerz só consulta a Kick quando uma ação usa este gatilho.

### Observações

- Só entram na lista pessoas que escreveram enquanto o Streamerz estava conectado.

## Follow

- Classe: gatilho
- Código: 35011
- Tipo: KickFollow
- Categoria: Kick/Channel & Stream
- Requisitos: a Kick conectada e uma fonte de seguidas em Contas > Kick

Dispara quando uma fonte identifica um seguidor na Kick.

### Campos

Nenhum.

### Argumentos

- `user`: o nome do seguidor.
- `userName`: o slug do seguidor na Kick, ou o nome em minúsculas.
- `userId`: o ID de usuário da Kick do seguidor.
- `userType`: `kick`.
- `followersCount`: o número de seguidores do canal, se informado.
- `followSource`: a fonte cuja entrega rodou a ação (streamlabs, streamelements, session ou webhook).
- `eventKey`: a chave da seguida, `kick-follow-<broadcaster user id>-<follower user id>-<unix time>`
  (`kick-follow-test-...` em um teste). Toda fonte que vê a mesma seguida recebe essa chave.
- `isTest`: verdadeiro para uma seguida de teste do Streamlabs ou do StreamElements.
- `messageId`: o ID da entrega naquela fonte.
- `eventTimestamp`: a hora do evento, ou a do recebimento quando a fonte não a informa.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Um total sozinho não dispara esta ação. O modo Automático usa todas as fontes configuradas e junta
entregas de fontes diferentes do mesmo seguidor em até dois minutos: são um único evento,
com uma `eventKey`, e a ação roda uma vez. O registro diz qual fonte entregou e quais
entregas eram o mesmo evento; a ferramenta `kick_follows` do MCP lista as recentes com as chaves e
as fontes.

Escolha uma reserva ao lado da fonte principal para uma segunda escutar também. Uma seguida vinda da
reserva espera 10 segundos: quando a principal entrega o mesmo seguidor nesse meio tempo, é a
principal que roda e a cópia da reserva é descartada; senão, a reserva roda. Dos dois jeitos,
roda uma vez, com uma `eventKey`. O modo Automático faz o mesmo em uma ordem fixa: o relay, o
login no kick.com, Streamlabs e depois StreamElements, contando só os conectados. Vincule o mesmo canal da Kick no Streamlabs ou no StreamElements. Os dois ignoram quem
segue de novo. As seguidas de teste deles também rodam a ação, então confira `isTest` antes de enviar uma
mensagem ou dar pontos.

## Stream Online

- Classe: gatilho
- Código: 35012
- Tipo: KickStreamOnline
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando o canal entra ao vivo na Kick.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.
- `title`, `status`, `categoryId`, `categoryName`, `categoryThumbnail`, `category.id`, `category.name`, `category.thumbnail`, `startedAt`: o título e a categoria da live, como a Kick informa quando ela começa.
- `channel`: o nome do canal.

### Quando

Quando a Kick informa que a live começou.

## Stream Offline

- Classe: gatilho
- Código: 35013
- Tipo: KickStreamOffline
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando o canal sai do ar na Kick.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.
- `title`, `status`, `categoryId`, `categoryName`, `categoryThumbnail`, `category.id`, `category.name`, `category.thumbnail`, `startedAt`: o título e a categoria que o Streamerz viu por último.
- `endedAt`: quando a live terminou, como o Streamerz viu.
- `channel`: o nome do canal.

### Quando

Quando a Kick informa que a live terminou.

## Resubscription

- Classe: gatilho
- Código: 35015
- Tipo: KickResubscription
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando um inscrito renova por mais de um mês.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: o inscrito.
- `months`, `monthsSubscribed`: o número de meses.
- `duration`: `1`.
- `subscribedAt`: quando o Streamerz viu o evento.
- `expiresAt`: vazio.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa um evento de inscrição com mais de 1 mês. Uma inscrição de um único mês dispara Subscription no lugar.

## User Timed Out

- Classe: gatilho
- Código: 35018
- Tipo: KickUserTimedOut
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando um usuário leva um castigo no chat da Kick.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: o usuário castigado.
- `createdById`, `createdByUsername`, `createdByDisplayName`, `bannedBy`: o moderador que fez isso.
- `createdAt`: quando o Streamerz viu o evento.
- `reason`: o motivo informado, se houver.
- `expiresAt`: quando o castigo acaba, como a Kick informa.
- `duration`: a duração do castigo em segundos.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa um castigo (um banimento que não é permanente). Banimentos permanentes disparam User Banned no lugar.

### Observações

- A Kick informa o castigo em minutos. O Streamerz passa `duration` em segundos.

## Channel Update

- Classe: gatilho
- Código: 35020
- Tipo: KickChannelUpdate
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando o título ou a categoria da live muda na Kick.

### Campos

Nenhum.

### Argumentos

- `title`, `status`, `categoryId`, `categoryName`, `categoryThumbnail`, `category.id`, `category.name`, `category.thumbnail`, `startedAt`: o título e a categoria agora.
- `statusUpdated`: `true` quando o título mudou.
- `oldStatus`: o título de antes.
- `categoryUpdated`: `true` quando a categoria mudou.
- `oldCategoryId`, `oldCategoryName`, `oldCategoryThumbnail`: a categoria de antes.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa uma mudança na transmissão ou no canal. O título e a categoria são comparados com os últimos que o Streamerz viu.

## Viewer Count Update

- Classe: gatilho
- Código: 35023
- Tipo: KickViewerCountUpdate
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada, com a live no ar

Dispara quando a contagem de espectadores muda.

### Campos

Nenhum.

### Argumentos

- `viewerCount`, `viewers`: a nova contagem de espectadores.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.
- `title`, `status`, `categoryId`, `categoryName`, `categoryThumbnail`, `category.id`, `category.name`, `category.thumbnail`, `startedAt`: o título e a categoria da live.

### Quando

Uma vez por minuto enquanto a live está no ar, e só se a contagem for diferente da verificação anterior. O Streamerz só consulta a Kick quando uma ação usa este gatilho.

## Kicks Gifted

- Classe: gatilho
- Código: 35025
- Tipo: KickKicksGifted
- Categoria: Kick/Channel & Stream
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando alguém presenteia Kicks.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem enviou.
- `kicks.amount`, `amount`: quantos Kicks.
- `kicks.name`: o nome do presente.
- `kicks.type`, `kicks.tier`: o tipo e o nível do presente.
- `kicks.pinnedTimeSeconds`: por quanto tempo o presente fica fixado.
- `kicks.createdAt`: quando o presente foi feito.
- `message`: a mensagem enviada com o presente.
- `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`, `input0`, `inputEscaped0`, `inputUrlEncoded0` e assim por diante: a mensagem, e cada uma das palavras dela.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa um presente de Kicks.

## Ad Break Begin

- Classe: gatilho
- Código: 35026
- Tipo: KickAdBreakBegin
- Categoria: Kick/Channel & Stream
- Requisitos: indisponível

Mantido para ações importadas. O Streamerz não recebe este evento da Kick.

### Campos

Nenhum.

### Argumentos

- `duration`: a duração do intervalo de anúncios em segundos.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Este gatilho não pode disparar. Use Get Ad Status para conferir o estado atual.

## Ad Break End

- Classe: gatilho
- Código: 35027
- Tipo: KickAdBreakEnd
- Categoria: Kick/Channel & Stream
- Requisitos: indisponível

Mantido para ações importadas. O Streamerz não recebe este evento da Kick.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Este gatilho não pode disparar. Use Get Ad Status para conferir o estado atual.
