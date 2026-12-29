# Twitch / Shared Chat (gatilhos)

O Shared Chat da Twitch: as sessões em que vários canais dividem um chat, e os avisos e a moderação que vêm dos outros canais nele.

## Session Begin

- Classe: gatilho
- Código: 474
- Tipo: TwitchSharedChatSessionBegin
- Categoria: Twitch/Shared Chat/Sessions
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando uma sessão de Shared Chat começa com este canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.
- `host.userId`, `host.userLogin`, `host.userName`: o canal que hospeda o chat compartilhado.
- `host.isSubscribed`, `host.isModerator`, `host.isVip`: sempre false.

### Quando

Quando a Twitch envia o evento de início de sessão (`channel.shared_chat.begin`).

### Observações

- Só o login do próprio streamer recebe esses eventos de sessão.

## Session Update

- Classe: gatilho
- Código: 475
- Tipo: TwitchSharedChatSessionUpdate
- Categoria: Twitch/Shared Chat/Sessions
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando uma sessão de Shared Chat deste canal muda.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.
- `host.userId`, `host.userLogin`, `host.userName`: o canal que hospeda o chat compartilhado.
- `host.isSubscribed`, `host.isModerator`, `host.isVip`: sempre false.

### Quando

Quando a Twitch envia o evento de atualização de sessão (`channel.shared_chat.update`).

### Observações

- Só o login do próprio streamer recebe esses eventos de sessão.

## Session End

- Classe: gatilho
- Código: 476
- Tipo: TwitchSharedChatSessionEnd
- Categoria: Twitch/Shared Chat/Sessions
- Requisitos: um login na Twitch como streamer

Inicia as ações dele quando uma sessão de Shared Chat com este canal termina.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `broadcastIsAffiliate`, `broadcastIsPartner`: sempre false.
- `sessionId`: o ID da sessão.
- `host.userId`, `host.userLogin`, `host.userName`: o canal que hospeda o chat compartilhado.
- `host.isSubscribed`, `host.isModerator`, `host.isVip`: sempre false.

### Quando

Quando a Twitch envia o evento de fim de sessão (`channel.shared_chat.end`).

### Observações

- Só o login do próprio streamer recebe esses eventos de sessão.

## Announcement

- Classe: gatilho
- Código: 481
- Tipo: TwitchSharedChatAnnouncement
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando outro canal no chat compartilhado faz um anúncio.

### Campos

Nenhum.

### Argumentos

O mesmo que Announcement neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo anúncio vem de outro canal da sessão.

### Observações

- Um anúncio deste próprio canal dispara Announcement, não este gatilho.

## Raid

- Classe: gatilho
- Código: 482
- Tipo: TwitchSharedChatRaid
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando outro canal no chat compartilhado faz um raid em alguém.

### Campos

Nenhum.

### Argumentos

O mesmo que Raid neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo raid vem de outro canal da sessão.

### Observações

- Um raid deste próprio canal dispara Raid, não este gatilho.

## Prime Paid Upgrade

- Classe: gatilho
- Código: 483
- Tipo: TwitchSharedChatPrimePaidUpgrade
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando um espectador troca uma inscrição Prime por uma paga em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Prime Paid Upgrade neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo troca de Prime para paga vem de outro canal da sessão.

### Observações

- Uma troca neste próprio canal dispara Prime Paid Upgrade, não este gatilho.

## Gift Paid Upgrade

- Classe: gatilho
- Código: 484
- Tipo: TwitchSharedChatGiftPaidUpgrade
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando uma inscrição presenteada vira paga em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Gift Paid Upgrade neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo troca de presente para paga vem de outro canal da sessão.

### Observações

- Uma troca neste próprio canal dispara Gift Paid Upgrade, não este gatilho.

## Pay It Forward

- Classe: gatilho
- Código: 485
- Tipo: TwitchSharedChatPayItForward
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando um espectador passa uma inscrição adiante em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Pay It Forward neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo passar adiante vem de outro canal da sessão.

### Observações

- Passar adiante neste próprio canal dispara Pay It Forward, não este gatilho.

## Sub

- Classe: gatilho
- Código: 486
- Tipo: TwitchSharedChatSub
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando alguém se inscreve em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Sub neste canal (`tier`, `isMultiMonth`, `multiMonthDuration`, `multiMonthTenure`...), mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo inscrição vem de outro canal da sessão.

### Observações

- Uma inscrição neste próprio canal dispara Sub, não este gatilho.

## Resub

- Classe: gatilho
- Código: 487
- Tipo: TwitchSharedChatResub
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando alguém renova a inscrição em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Resub neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo renovação vem de outro canal da sessão.

### Observações

- Uma renovação neste próprio canal dispara Resub, não este gatilho.

## Sub Gift

- Classe: gatilho
- Código: 488
- Tipo: TwitchSharedChatSubGift
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando alguém presenteia uma inscrição em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Sub Gift neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo inscrição presenteada vem de outro canal da sessão.

### Observações

- Um presente neste próprio canal dispara Sub Gift, não este gatilho.

## Community Sub Gift

- Classe: gatilho
- Código: 489
- Tipo: TwitchSharedChatCommunitySubGift
- Categoria: Twitch/Shared Chat/Subscriptions
- Requisitos: um login na Twitch que leia o chat

Inicia as ações dele quando alguém presenteia inscrições à comunidade em outro canal do chat compartilhado.

### Campos

Nenhum.

### Argumentos

O mesmo que Community Sub Gift neste canal, mais:

- `fromSharedChat`: true.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o aviso.

### Quando

Quando um aviso de chat compartilhado do tipo presente à comunidade vem de outro canal da sessão.

### Observações

- Um presente à comunidade neste próprio canal dispara Community Sub Gift, não este gatilho.

## User Banned

- Classe: gatilho
- Código: 490
- Tipo: TwitchSharedChatUserBanned
- Categoria: Twitch/Shared Chat/Moderation
- Requisitos: um login na Twitch que modere o canal (o streamer ou um moderador)

Inicia as ações dele quando outro canal no chat compartilhado bane um usuário.

### Campos

Nenhum.

### Argumentos

- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que baniu o usuário.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o banimento.
- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`...: o usuário banido.
- `reason`: o motivo informado.
- `fromSharedChat`: true.

### Quando

Quando outro canal da sessão bane um usuário no chat compartilhado. Um banimento feito neste canal dispara o gatilho comum, não este.

## User Unbanned

- Classe: gatilho
- Código: 491
- Tipo: TwitchSharedChatUserUnbanned
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que modere o canal (o streamer ou um moderador)

Inicia as ações dele quando outro canal no chat compartilhado desbane um usuário.

### Campos

Nenhum.

### Argumentos

- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que desbaniu o usuário.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o desbanimento.
- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`...: o usuário.
- `reason`: o motivo informado.
- `fromSharedChat`: true.

### Quando

Quando outro canal da sessão desbane um usuário no chat compartilhado. Um desbanimento feito neste canal dispara o gatilho comum, não este.

## User Timedout

- Classe: gatilho
- Código: 492
- Tipo: TwitchSharedChatUserTimedout
- Categoria: Twitch/Shared Chat/Moderation
- Requisitos: um login na Twitch que modere o canal (o streamer ou um moderador)

Inicia as ações dele quando outro canal no chat compartilhado dá um castigo a um usuário.

### Campos

Nenhum.

### Argumentos

- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que deu o castigo.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio o castigo.
- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`...: o usuário.
- `reason`: o motivo informado.
- `endsAt`: quando o castigo acaba, quando a Twitch informa.
- `fromSharedChat`: true.

### Quando

Quando outro canal da sessão dá um castigo a um usuário no chat compartilhado. Um castigo dado neste canal dispara o gatilho comum, não este.

## User Untimedout

- Classe: gatilho
- Código: 493
- Tipo: TwitchSharedChatUserUntimedout
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que modere o canal (o streamer ou um moderador)

Inicia as ações dele quando outro canal no chat compartilhado encerra antes o castigo de um usuário.

### Campos

Nenhum.

### Argumentos

- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que retirou o castigo.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal de onde veio a ação.
- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`...: o usuário.
- `reason`: o motivo informado.
- `fromSharedChat`: true.

### Quando

Quando outro canal da sessão retira o castigo de um usuário no chat compartilhado. Um castigo retirado neste canal dispara o gatilho comum, não este.

## Message Deleted

- Classe: gatilho
- Código: 494
- Tipo: TwitchSharedChatMessageDeleted
- Categoria: Twitch/Shared Chat/Moderation
- Requisitos: um login na Twitch que modere o canal (o streamer ou um moderador)

Inicia as ações dele quando outro canal no chat compartilhado apaga uma mensagem.

### Campos

Nenhum.

### Argumentos

- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que apagou a mensagem.
- `sourceBroadcasterId`, `sourceBroadcasterUsername`, `sourceBroadcasterDisplayName`: o canal em que a mensagem foi apagada.
- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o streamer.
- `user`, `userName`, `userId`...: o autor da mensagem.
- `targetMessageId`: o ID da mensagem apagada.
- `message`: o texto da mensagem apagada.
- `fromSharedChat`: true.

### Quando

Quando outro canal da sessão apaga uma mensagem no chat compartilhado.

### Observações

- Apagar uma mensagem neste canal dispara Chat Message Deleted, não este gatilho.

## Shared Modiversary

- Classe: gatilho
- Código: 498
- Tipo: TwitchSharedModiversary
- Categoria: Twitch/Shared Chat/Messages & Announcements
- Requisitos: um login na Twitch que leia o chat

Pensado para iniciar as ações dele quando o aniversário de moderação de um espectador é compartilhado no chat compartilhado.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Ainda não dispara (veja Observações).

### Observações

- O Streamerz ainda não dispara isto.
