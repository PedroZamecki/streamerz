# TikTok / Chat (gatilhos)

Mensagens de chat de uma live do TikTok. Precisam de um canal do TikTok definido: o Streamerz conecta à live dele sozinho.

## Chat Message

- Classe: gatilho
- Código: 41001
- Tipo: TikTokChatMessage
- Categoria: TikTok/Chat
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara em toda mensagem comum enviada no chat da live do TikTok.

### Campos

Nenhum.

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `message`: o texto do comentário.
- `color`: a cor do nome no modo escuro do TikTok.
- `badges`: uma lista de emblemas, cada um com `key`, `name` e `imageUrl`.
- `channel`: o canal como foi definido.
- Os demais campos do evento de chat, como `userId`, `uniqueId`, `msgId`, `createTime`, `isModerator`, `isSubscriber`, `followRole` e `emotes`.

### Quando

Dispara a cada comentário do chat conforme ele chega. Comentários enviados antes de o Streamerz entrar na live não disparam: quando chegam nos primeiros segundos depois de conectar, só aparecem no chat.

### Observações

Nenhum.

## Room Pin

- Classe: gatilho
- Código: 41013
- Tipo: TikTokRoomPin
- Categoria: TikTok/Chat
- Requisitos: um canal do TikTok definido e conectado

Dispara quando um comentário é fixado ou desafixado no chat da TikTok LIVE.

### Campos

Nenhum.

### Argumentos

- `user`: o usuário cujo comentário foi fixado.
- `message`: o conteúdo do comentário fixado.
- `channel`: o nome do canal do TikTok.
- `action`: a ação de fixação (pin ou unpin).

### Quando

Quando um comentário é fixado ou desafixado durante a TikTok LIVE.

## Message Deleted

- Classe: gatilho
- Código: 41014
- Tipo: TikTokMessageDeleted
- Categoria: TikTok/Chat
- Requisitos: um canal do TikTok definido e conectado

Dispara quando o TikTok apaga mensagens durante uma LIVE.

### Campos

Nenhum.

### Argumentos

- `channel`: o nome do canal do TikTok.
- `messageIds`, `userIds`: os IDs de mensagens e de usuários apagados que o TikTok informa.
- `messageId`, `userId`: o primeiro ID de mensagem e de usuário apagados, quando houver.

### Quando

Quando o TikTok entrega um evento de moderação `messageDelete` durante uma LIVE.

## Message Pinned

- Classe: gatilho
- Código: 41015
- Tipo: TikTokMessagePinned
- Categoria: TikTok/Chat
- Requisitos: um canal do TikTok definido e conectado

Dispara quando um comentário é fixado no chat da TikTok LIVE.

### Campos

Nenhum.

### Argumentos

- `user`, `userId`, `uniqueId`: o usuário cujo comentário foi fixado.
- `message`, `messageId`, `pinMsgId`: o texto do comentário fixado e os IDs da mensagem.
- `pinnedBy`: quem fixou, se informado.
- `channel`: o nome do canal do TikTok.

### Quando

Quando um comentário é fixado durante a TikTok LIVE.

## Message Unpinned

- Classe: gatilho
- Código: 41016
- Tipo: TikTokMessageUnpinned
- Categoria: TikTok/Chat
- Requisitos: um canal do TikTok definido e conectado

Dispara quando um comentário fixado é desafixado no chat da TikTok LIVE.

### Campos

Nenhum.

### Argumentos

- `user`, `userId`, `uniqueId`: o usuário cujo comentário foi desafixado.
- `message`, `messageId`, `pinMsgId`: o texto e os IDs do comentário desafixado, se informados.
- `pinnedBy`: quem desafixou, se informado.
- `channel`: o nome do canal do TikTok.

### Quando

Quando um comentário é desafixado durante a TikTok LIVE.
