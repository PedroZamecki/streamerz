# Twitch / Channel (gatilhos)

Gatilhos do canal da Twitch: seguidas, estado da live, espectadores, emotes, pessoas no chat e conexões.

## Follow

- Classe: gatilho
- Código: 101
- Tipo: TwitchFollow
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando alguém segue o canal na Twitch.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`: quem seguiu.
- Os outros campos de usuário (`isSubscribed`, `isModerator`, `isVip`, `badges`...) ficam com os valores padrão.

### Quando

Quando a Twitch informa uma nova seguida do canal.

## Stream Update

- Classe: gatilho
- Código: 118
- Tipo: TwitchStreamUpdate
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o título ou a categoria do canal é atualizado.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `status`, `game`, `gameName`, `gameId`, `gameBoxArt`: o novo título e a nova categoria.
- `oldStatus`, `oldGameId`, `oldGameName`, `oldGameBoxArt`: o título e a categoria de antes da atualização.
- `statusUpdate`: verdadeiro quando o título mudou.
- `gameUpdate`: verdadeiro quando a categoria mudou.

### Quando

Cada vez que a Twitch informa uma atualização do canal.

## Stream Update Game On Connect

- Classe: gatilho
- Código: 123
- Tipo: TwitchStreamUpdateGameOnConnect
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: nada

Listado para a atualização de live enviada quando uma conexão começa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Nunca, por enquanto.

### Observações

- O Streamerz ainda não dispara isto.

## Present Viewers

- Classe: gatilho
- Código: 124
- Tipo: TwitchPresentViewers
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer). A Twitch só lista quem está no chat para o streamer ou um moderador.

Dispara com as pessoas no chat do canal enquanto a live está no ar.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `users`: as pessoas no chat, cada uma com `id`, `login` e `display`.
- `isLive`: true.
- `isTest`: false.

### Quando

A cada 5 minutos enquanto a live está no ar e uma ação usa este gatilho. São listadas até 1000 pessoas. Se a Twitch não devolver a lista, nada dispara.

## Stream Online

- Classe: gatilho
- Código: 154
- Tipo: TwitchStreamOnline
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o canal entra ao vivo.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `startedAt`: quando a live começou, como a Twitch informa.
- `game`, `gameId`, `tagCount`, `tags`: vazios, zero ou uma lista vazia. O Streamerz não os preenche aqui.

### Quando

Quando a Twitch informa que a live começou.

### Observações

- Use Stream Update para a categoria. Os campos de jogo aqui ficam vazios.
- Se as primeiras palavras da Twitch estiverem configuradas para reiniciar quando a live começa, o Streamerz as reinicia aqui.

## Stream Offline

- Classe: gatilho
- Código: 155
- Tipo: TwitchStreamOffline
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o canal sai do ar.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `endedAt`: a hora em que o Streamerz recebeu o evento, em ISO 8601 UTC.

### Quando

Quando a Twitch informa que a live terminou.

### Observações

- O Streamerz remove as fixações do chat da Twitch quando a live termina.

## Viewer Count Update

- Classe: gatilho
- Código: 164
- Tipo: TwitchViewerCountUpdate
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando a contagem de espectadores ao vivo muda.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `viewerCount`: a nova contagem de espectadores.

### Quando

Uma vez por minuto enquanto a live está no ar e uma ação usa este gatilho. Dispara quando a contagem difere da verificação anterior.

## Broadcaster Authenticated

- Classe: gatilho
- Código: 173
- Tipo: TwitchBroadcasterAuthenticated
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o Streamerz conecta à Twitch pela conta do streamer.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.

### Quando

Quando a conexão do streamer com a Twitch sobe. Não dispara em reconexões automáticas.

## Broadcaster Chat Connected

- Classe: gatilho
- Código: 174
- Tipo: TwitchBroadcasterChatConnected
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o chat da Twitch do streamer conecta.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.

### Quando

Quando a conexão do streamer com a Twitch sobe, ao mesmo tempo que Broadcaster Authenticated. Não dispara em reconexões automáticas.

## Broadcaster Chat Disconnected

- Classe: gatilho
- Código: 175
- Tipo: TwitchBroadcasterChatDisconnected
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando o chat da Twitch do streamer desconecta.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer, quando a conexão foi perdida. Nenhum quando o Streamerz desconecta da Twitch.

### Quando

Quando a conexão é perdida, ou quando o Streamerz desconecta da Twitch.

## SevenTV Emote Removed

- Classe: gatilho
- Código: 181
- Tipo: TwitchSevenTVEmoteRemoved
- Categoria: Twitch/Channel/Emotes & Badges
- Requisitos: um login na Twitch (o streamer)

Dispara quando um emote do 7TV é removido do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: o endereço da imagem do emote.

### Quando

Enquanto o canal da Twitch está conectado e uma ação usa um dos gatilhos de emote do 7TV ou BetterTTV, cada vez que o 7TV informa um emote removido.

## BetterTTV Emote Removed

- Classe: gatilho
- Código: 183
- Tipo: TwitchBetterTTVEmoteRemoved
- Categoria: Twitch/Channel/Emotes & Badges
- Requisitos: um login na Twitch (o streamer)

Dispara quando um emote do BetterTTV é removido do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: o endereço da imagem do emote.

### Quando

Enquanto o canal da Twitch está conectado e uma ação usa um dos gatilhos de emote do 7TV ou BetterTTV, cada vez que o BetterTTV informa um emote removido.

## Warning Acknowledged

- Classe: gatilho
- Código: 471
- Tipo: TwitchWarningAcknowledged
- Categoria: Twitch/Channel/Follow & Stream
- Requisitos: um login na Twitch (o streamer)

Dispara quando um usuário reconhece um aviso do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`: quem reconheceu o aviso.

### Quando

Quando a Twitch informa que um usuário reconheceu um aviso.
