# Kick / Moderation (gatilhos)

Gatilhos para ações de moderação na Kick: banimentos.

## User Banned

- Classe: gatilho
- Código: 35019
- Tipo: KickUserBanned
- Categoria: Kick/Moderation
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando um usuário é banido na Kick.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: o usuário banido.
- `createdById`, `createdByUsername`, `createdByDisplayName`, `bannedBy`: o moderador que baniu.
- `createdAt`: quando o Streamerz viu o banimento.
- `reason`: o motivo informado, se houver.
- `expiresAt`: vazio em um banimento permanente.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa um banimento permanente. Um castigo dispara User Timed Out no lugar.

## Message Deleted

- Classe: gatilho
- Código: 35028
- Tipo: KickMessageDeleted
- Categoria: Kick/Moderation
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando uma mensagem do chat é apagada na Kick.

### Campos

Nenhum.

### Argumentos

- `messageId`: o ID da mensagem apagada.
- `deletedBy`: o moderador que a apagou, se informado.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando o feed da sala de chat da Kick envia um `MessageDeletedEvent`.
