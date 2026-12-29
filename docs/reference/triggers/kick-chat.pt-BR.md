# Kick / Chat (gatilhos)

Gatilhos para o chat da Kick: o chat conectando e desconectando, e cada mensagem.

## Broadcaster Chat Connected

- Classe: gatilho
- Código: 35002
- Tipo: KickBroadcasterChatConnected
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara quando o Streamerz conecta ao chat da Kick do canal.

### Campos

Nenhum.

### Argumentos

- `channel`: o nome do canal.
- `channelId`: o ID do canal da Kick.
- `chatroomId`: o ID da sala de chat da Kick.

### Quando

Cada vez que o chat da Kick conecta.

## Broadcaster Chat Disconnected

- Classe: gatilho
- Código: 35003
- Tipo: KickBroadcasterChatDisconnected
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara quando o chat da Kick desconecta.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Quando um chat da Kick conectado cai, quando o servidor o fecha ou quando o Streamerz o desconecta. Não dispara enquanto o chat não está conectado.

## First Words

- Classe: gatilho
- Código: 35008
- Tipo: KickFirstWords
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara na primeira mensagem que um usuário envia no chat da Kick.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Message, mais:

- `firstMessage`: `true`.

### Quando

Quando um usuário escreve na Kick pela primeira vez desde que o Streamerz começou a registrar quem já falou. Dispara antes de Chat Message para a mesma mensagem.

### Observações

- O Streamerz esquece quem já falou quando o canal da Kick é trocado.

## Chat Message

- Classe: gatilho
- Código: 35010
- Tipo: KickChatMessage
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara em toda mensagem do chat da Kick.

### Campos

Nenhum.

### Argumentos

- `user`: o nome de quem enviou (como a Kick mostra).
- `userName`: o slug de quem enviou na Kick, ou o nome em minúsculas.
- `userId`: o ID de usuário da Kick de quem enviou.
- `userType`: `kick`.
- `userSlug`: o slug de quem enviou na Kick.
- `color`: a cor do nome, como `#RRGGBB`.
- `colorR`, `colorG`, `colorB`: os valores de vermelho, verde e azul da cor.
- `message`: o texto da mensagem.
- `messageStripped`: a mensagem sem os nomes dos emotes, com espaços simples.
- `messageId`: o ID da mensagem na Kick.
- `emoteCount`: quantos emotes a mensagem tem.
- `emotes`: uma lista JSON dos emotes, cada um com `name` e `imageUrl`.
- `badgeCount`, `badge`: quantos emblemas quem enviou tem, e os tipos deles.
- `badges`: uma lista dos emblemas, cada um com `key`, `name` e `imageUrl`.
- `isBroadcaster`, `isModerator`, `isSubscribed`, `isSubscriber`, `isVip`: os papéis de quem enviou. `isSubscribed` e `isSubscriber` são a mesma coisa.
- `isInternal`: `false`.
- `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`, `input0`, `inputEscaped0`, `inputUrlEncoded0` e assim por diante: a mensagem, e cada uma das palavras dela.
- `isReply`, `replyTo`, `replyToMessage`: só em respostas, com o nome e o texto da mensagem respondida.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Cada vez que uma mensagem chega no chat da Kick, inclusive as do próprio streamer.

## Chat Mode Changed

- Classe: gatilho
- Código: 35029
- Tipo: KickChatModeChanged
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara quando configurações da sala de chat da Kick, como modo lento, só para seguidores ou só para inscritos, mudam.

### Campos

Nenhum.

### Argumentos

- `emoteMode`, `slowMode`, `slowModeInterval`, `followersMode`, `subscribersMode`: os modos da sala de chat e o intervalo do modo lento.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick envia um `ChatroomUpdatedEvent`.

## Message Pinned

- Classe: gatilho
- Código: 35030
- Tipo: KickMessagePinned
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara quando uma mensagem é fixada no chat da Kick.

### Campos

Nenhum.

### Argumentos

- `messageId`: o ID da mensagem fixada.
- `message`: o texto da mensagem fixada.
- `duration`: a duração da fixação em segundos ou minutos, se houver.
- `user`, `userId`: quem enviou a mensagem fixada.
- `pinnedBy`: o moderador que a fixou, se informado.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick envia um `PinnedMessageCreatedEvent`.

## Message Unpinned

- Classe: gatilho
- Código: 35031
- Tipo: KickMessageUnpinned
- Categoria: Kick/Chat
- Requisitos: um canal da Kick definido

Dispara quando a mensagem fixada é removida do chat da Kick.

### Campos

Nenhum.

### Argumentos

- `messageId`: o ID da mensagem desafixada, se incluído.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick envia um `PinnedMessageDeletedEvent`.
