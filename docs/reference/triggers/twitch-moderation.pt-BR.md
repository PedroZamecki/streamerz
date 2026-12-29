# Twitch / Moderation (gatilhos)

Eventos de moderação no canal: banimentos, castigos, mudanças de moderadores e VIPs, shoutouts, modos do chat, AutoMod e
usuários suspeitos.

## User Timed Out

- Classe: gatilho
- Código: 136
- Tipo: TwitchUserTimedOut
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um espectador levou um castigo no chat do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o espectador castigado.
- `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`: os outros indicadores do espectador, falsos ou vazios aqui.
- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que fez isso.
- `reason`: o motivo informado.
- `isPermanent`: false.
- `endsAt`: quando o castigo acaba.
- `duration`: a duração do castigo, em segundos.

### Quando

Quando o evento de banimento do canal chega com `is_permanent` falso.

### Observações

- As mensagens do espectador são marcadas como removidas na tela de chat do Streamerz.

## User Banned

- Classe: gatilho
- Código: 137
- Tipo: TwitchUserBanned
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um espectador foi banido do chat do canal.

### Campos

Nenhum.

### Argumentos

O mesmo que User Timed Out, com `isPermanent` verdadeiro e sem `endsAt` nem `duration`.

### Quando

Quando o evento de banimento do canal chega com `is_permanent` verdadeiro.

### Observações

- As mensagens do espectador são marcadas como removidas na tela de chat do Streamerz.

## User Untimed Out

- Classe: gatilho
- Código: 145
- Tipo: TwitchUserUntimedOut
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um castigo foi retirado.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o espectador.
- `createdById`, `createdByUsername`, `createdByDisplayName`: o moderador que o retirou.

### Quando

Quando chega o evento de desbanimento do canal.

### Observações

- A Twitch envia um único evento tanto para um banimento retirado quanto para um castigo retirado, então User Unbanned e User Untimed Out disparam nos dois casos.

## User Unbanned

- Classe: gatilho
- Código: 191
- Tipo: TwitchUserUnbanned
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um banimento foi retirado.

### Campos

Nenhum.

### Argumentos

O mesmo que User Untimed Out.

### Quando

Quando chega o evento de desbanimento do canal.

### Observações

- O mesmo evento inicia User Untimed Out. Veja aquela seção.

## Shoutout Created

- Classe: gatilho
- Código: 144
- Tipo: TwitchShoutoutCreated
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

O canal deu um shoutout a outro canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `targetUser`, `targetUserDisplayName`: o nome de exibição do canal que recebeu o shoutout.
- `targetUserName`, `targetUserLogin`: o login dele.
- `targetUserId`: o ID dele.
- `cooldownEndsAt`, `targetCooldownEndsAt`: quando terminam os intervalos de espera do shoutout.
- `viewerCount`: os espectadores que o evento informa.
- `moderator.userName`, `moderator.login`, `moderator.id`: o moderador que o deu.

### Quando

Quando chega o evento de criação de shoutout do canal.

## Shoutout Received

- Classe: gatilho
- Código: 156
- Tipo: TwitchShoutoutReceived
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Outro canal deu um shoutout a este canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `fromUser`: o nome de exibição do canal que deu o shoutout.
- `fromUserName`: o login dele.
- `fromUserId`: o ID dele.
- `viewerCount`: os espectadores que o evento informa.

### Quando

Quando chega o evento de recebimento de shoutout do canal.

## Shield Mode Begin

- Classe: gatilho
- Código: 151
- Tipo: TwitchShieldModeBegin
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

O Shield Mode foi ligado.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.

### Quando

Quando chega o evento de início do shield mode do canal.

## Shield Mode End

- Classe: gatilho
- Código: 152
- Tipo: TwitchShieldModeEnd
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

O Shield Mode foi desligado.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.

### Quando

Quando chega o evento de fim do shield mode do canal.

## Moderator Added

- Classe: gatilho
- Código: 187
- Tipo: TwitchModeratorAdded
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um espectador virou moderador do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o novo moderador.
- `isModerator`: true.
- `isVip`, `isSubscribed`, `badges`, `badgeCount`: os outros indicadores do espectador, falsos ou vazios aqui.

### Quando

Quando chega o evento de moderador adicionado do canal.

## Moderator Removed

- Classe: gatilho
- Código: 188
- Tipo: TwitchModeratorRemoved
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um moderador foi removido do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o antigo moderador.
- `isModerator`: false.
- `isVip`, `isSubscribed`, `badges`, `badgeCount`: os outros indicadores do espectador, falsos ou vazios aqui.

### Quando

Quando chega o evento de moderador removido do canal.

## Vip Added

- Classe: gatilho
- Código: 189
- Tipo: TwitchVipAdded
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um espectador virou VIP do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o novo VIP.
- `isVip`: true.
- `isModerator`, `isSubscribed`, `badges`, `badgeCount`: os outros indicadores do espectador, falsos ou vazios aqui.

### Quando

Quando chega o evento de VIP adicionado do canal.

## Vip Removed

- Classe: gatilho
- Código: 190
- Tipo: TwitchVipRemoved
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um VIP foi removido do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o antigo VIP.
- `isVip`: false.
- `isModerator`, `isSubscribed`, `badges`, `badgeCount`: os outros indicadores do espectador, falsos ou vazios aqui.

### Quando

Quando chega o evento de VIP removido do canal.

## Unban Request Created

- Classe: gatilho
- Código: 195
- Tipo: TwitchUnbanRequestCreated
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um espectador banido pediu para ser desbanido.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o espectador que pediu.
- `requestId`: o ID do pedido.
- `text`: a mensagem do espectador.
- `createdAt`: quando o pedido foi feito.

### Quando

Quando chega o evento de criação de pedido de desbanimento do canal.

## Unban Request Approved

- Classe: gatilho
- Código: 192
- Tipo: TwitchUnbanRequestApproved
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um moderador aprovou um pedido de desbanimento.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o espectador que pediu.
- `moderator.userName`, `moderator.login`, `moderator.id`: o moderador que o resolveu.
- `requestId`: o ID do pedido.
- `message`: a resposta que o moderador escreveu.
- `createdAt`: quando o Streamerz recebeu o evento.

### Quando

Quando o evento de pedido de desbanimento resolvido tem o status `approved`.

## Unban Request Denied

- Classe: gatilho
- Código: 193
- Tipo: TwitchUnbanRequestDenied
- Categoria: Twitch/Moderation/Bans & Timeouts
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um moderador negou um pedido de desbanimento.

### Campos

Nenhum.

### Argumentos

O mesmo que Unban Request Approved.

### Quando

Quando o evento de pedido de desbanimento resolvido tem qualquer status diferente de `approved`.

### Observações

- Qualquer resultado que não seja uma aprovação conta como negação.

## Chat Emote Mode On

- Classe: gatilho
- Código: 451
- Tipo: TwitchChatEmoteModeOn
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Emote Mode foi ligado no chat.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `emoteMode`, `followerMode`, `followerModeDuration` (minutos), `slowMode`, `slowModeWaitTime` (segundos), `subscriberOnly`, `uniqueMode`: todas as configurações do chat como estão agora.

### Quando

Quando uma atualização das configurações do chat mostra o Emote Mode ligado, e antes estava desligado.

### Observações

- Cada atualização das configurações é comparada com a anterior. A primeira depois de conectar é comparada com as configurações que o Streamerz leu ao conectar.

## Chat Emote Mode Off

- Classe: gatilho
- Código: 452
- Tipo: TwitchChatEmoteModeOff
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Emote Mode foi desligado no chat.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando uma atualização das configurações do chat mostra o Emote Mode desligado, e antes estava ligado.

### Observações

- Cada atualização das configurações é comparada com a anterior, como em Chat Emote Mode On.

## Chat Follower Mode On

- Classe: gatilho
- Código: 453
- Tipo: TwitchChatFollowerModeOn
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Follower Mode foi ligado no chat.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando uma atualização das configurações do chat mostra o Follower Mode ligado, e antes estava desligado.

### Observações

- Chat Follower Mode Changed também dispara, ao mesmo tempo.

## Chat Follower Mode Off

- Classe: gatilho
- Código: 454
- Tipo: TwitchChatFollowerModeOff
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Follower Mode foi desligado no chat.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando uma atualização das configurações do chat mostra o Follower Mode desligado, e antes estava ligado.

### Observações

- Chat Follower Mode Changed também dispara, ao mesmo tempo.

## Chat Follower Mode Changed

- Classe: gatilho
- Código: 455
- Tipo: TwitchChatFollowerModeChanged
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Follower Mode foi ligado ou desligado, ou o limite de tempo dele mudou.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando o Follower Mode é ligado ou desligado, ou quando a duração muda com ele ligado.

### Observações

- Também dispara junto com Chat Follower Mode On ou Off, quando o Follower Mode é alternado.

## Chat Unique Mode On

- Classe: gatilho
- Código: 461
- Tipo: TwitchChatUniqueModeOn
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Unique Chat Mode foi ligado.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando uma atualização das configurações do chat mostra o Unique Chat Mode ligado, e antes estava desligado.

### Observações

- Cada atualização das configurações é comparada com a anterior, como em Chat Emote Mode On.

## Chat Unique Mode Off

- Classe: gatilho
- Código: 462
- Tipo: TwitchChatUniqueModeOff
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: um login na Twitch (com qualquer papel no canal)

O Unique Chat Mode foi desligado.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Emote Mode On.

### Quando

Quando uma atualização das configurações do chat mostra o Unique Chat Mode desligado, e antes estava ligado.

### Observações

- Cada atualização das configurações é comparada com a anterior, como em Chat Emote Mode On.

## Auto Mod Message Held

- Classe: gatilho
- Código: 463
- Tipo: TwitchAutoModMessageHeld
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

O AutoMod reteve uma mensagem do chat para um moderador conferir.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o autor da mensagem.
- `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`: o texto da mensagem.
- `input0`, `input1`... e as formas com escape e codificadas para URL: as palavras da mensagem.
- `messageId`: o ID da mensagem.
- `category`, `level`: a categoria e o nível do AutoMod.
- `reason`: por que foi retida.
- `heldAt`: quando foi retida.

### Quando

Quando chega o evento de mensagem retida do AutoMod.

## Auto Mod Message Update

- Classe: gatilho
- Código: 464
- Tipo: TwitchAutoModMessageUpdate
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Uma mensagem retida pelo AutoMod foi liberada ou negada.

### Campos

Nenhum.

### Argumentos

O mesmo que Auto Mod Message Held, com:

- `status`: o novo status da mensagem.
- `moderator.userName`, `moderator.login`, `moderator.id`: o moderador que agiu sobre ela.

### Quando

Quando chega o evento de atualização de mensagem do AutoMod.

## Warned User

- Classe: gatilho
- Código: 467
- Tipo: TwitchWarnedUser
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um moderador deu um aviso a um usuário no canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o usuário avisado.
- `moderator.userName`, `moderator.login`, `moderator.id`: o moderador que avisou.
- `reason`: o motivo informado.

### Quando

Quando chega o evento de envio de aviso do canal.

## Suspicious User Update

- Classe: gatilho
- Código: 468
- Tipo: TwitchSuspiciousUserUpdate
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um usuário foi marcado como suspeito, ou a marcação mudou.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o usuário.
- `moderator.userName`, `moderator.login`, `moderator.id`: o moderador do evento.
- `lowTrustStatus`: o status de baixa confiança do usuário.

### Quando

Quando chega o evento de atualização de usuário suspeito do canal.

## Suspicious User Message

- Classe: gatilho
- Código: 495
- Tipo: TwitchSuspiciousUserMessage
- Categoria: Twitch/Moderation/Automod & Safety
- Requisitos: um login na Twitch que modera o canal (o dono também conta)

Um usuário suspeito enviou uma mensagem no chat.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType` (`twitch`): o usuário.
- `message`, `msgId`, `rawInput`, `input0`...: a mensagem, como os argumentos de mensagem do chat a trazem.
- `lowTrustStatus`: o status de baixa confiança do usuário.
- `banEvasionEvaluation`: a avaliação de evasão de banimento da Twitch.
- `sharedBanChannelIds`: os canais que compartilham o banimento.

### Quando

Quando chega o evento de mensagem de usuário suspeito do canal.

## Modiversary

- Classe: gatilho
- Código: 497
- Tipo: TwitchModiversary
- Categoria: Twitch/Moderation/Roles & Shoutouts
- Requisitos: nada, o Streamerz nunca se inscreve nele

O aniversário de um moderador no canal.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

O Streamerz ainda não dispara isto.
