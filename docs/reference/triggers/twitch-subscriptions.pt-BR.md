# Twitch / Subscriptions (gatilhos)

Inscrições, renovações, presentes e gift bombs na Twitch, o contador de inscrições, os modos de chat para inscritos e as conexões que o Streamerz faz com a Twitch.

## Sub

- Classe: gatilho
- Código: 103
- Tipo: TwitchSub
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um espectador se inscreve no canal pela primeira vez.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- O inscrito: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- `tier`: `tier 1`, `tier 2`, `tier 3` ou `prime`.
- `isMultiMonth` e `multiMonthDuration` (meses comprados de uma vez, quando mais de um).
- `multiMonthTenure`: sempre 0, a Twitch não diz em que ponto de uma inscrição de vários meses isto está.
- `message`, `systemMessage` e `anonymous`.

### Quando

Quando a Twitch envia um aviso de inscrição no chat. Uma inscrição de outro canal em uma sessão de chat compartilhado dispara o gatilho de chat compartilhado no lugar.

### Observações

- Cada inscrição soma um ao contador de inscrições. Quando o contador chega à virada, Sub Counter Rollover dispara.

## Re Sub

- Classe: gatilho
- Código: 104
- Tipo: TwitchReSub
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um inscrito renova a inscrição.

### Campos

Nenhum.

### Argumentos

- O canal, o inscrito e o aviso, como em Sub.
- `tier`, `isMultiMonth`, `multiMonthDuration` e `multiMonthTenure` (sempre 0), como em Sub.
- `cumulative` (total de meses inscrito).
- `monthStreak` (meses seguidos) e `streakShared` (verdadeiro quando a Twitch compartilhou a sequência).
- `isGift`. Quando verdadeiro: `gifterUser`, `gifterUserName`, `gifterUserId`, e `anonymous` é o de quem presenteou.

### Quando

Quando a Twitch envia um aviso de renovação no chat. Uma renovação de outro canal em uma sessão de chat compartilhado dispara o gatilho de chat compartilhado no lugar.

### Observações

- Cada renovação soma um ao contador de inscrições, como em Sub.

## Gift Sub

- Classe: gatilho
- Código: 105
- Tipo: TwitchGiftSub
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um espectador presenteia uma inscrição a outro.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- Quem presenteou: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- `tier`.
- Quem recebeu: `recipientId`, `recipientUser` (nome de exibição), `recipientUserName` (login).
- `monthsGifted`, `totalSubsGifted` e `totalSubsGiftedShared` (o total de quem presenteou, como a Twitch conta).
- `fromGiftBomb` (verdadeiro quando é um dos de um gift bomb) e `subBombCount` (quantos presentes aquele gift bomb teve, 0 quando não é de um).
- `cumulativeMonths`: sempre 0.
- `anonymous`, `systemMessage`.

### Quando

Quando a Twitch envia um aviso de presente no chat. Um gift bomb envia um destes para cada presente, depois Gift Bomb dispara.

### Observações

- Cada presente soma um ao contador de inscrições, inclusive cada presente de um gift bomb.

## Gift Bomb

- Classe: gatilho
- Código: 106
- Tipo: TwitchGiftBomb
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando várias inscrições são presenteadas de uma vez (um gift bomb), com os destinatários.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- Quem presenteou: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- `tier`, `gifts` (quantos neste gift bomb), `totalGifts` e `totalGiftsShared` (o total de quem presenteou, como a Twitch conta) e `bonusGifts` (sempre false).
- Para cada destinatário, a partir de 0: `gift.recipientUser0`, `gift.recipientUserName0`, `gift.recipientId0`, depois o mesmo com 1, 2... Os destinatários são os que o Streamerz recebeu a tempo.

### Quando

Quando todos os presentes do gift bomb chegaram (cada um é um aviso Gift Sub). Se não chegarem todos, dispara 5 segundos depois do aviso do gift bomb, com os destinatários que chegaram até ali.

### Observações

- O gift bomb em si não soma ao contador de inscrições. Cada presente dele soma, pelo Gift Sub.

## Community Goal Contribution

- Classe: gatilho
- Código: 116
- Tipo: TwitchCommunityGoalContribution
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: nada ainda (nunca dispara)

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

## Community Goal Ended

- Classe: gatilho
- Código: 117
- Tipo: TwitchCommunityGoalEnded
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: nada ainda (nunca dispara)

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

## Sub Counter Rollover

- Classe: gatilho
- Código: 121
- Tipo: TwitchSubCounterRollover
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o contador de inscrições chega ao número de virada definido para a conta da Twitch.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- `subCounter`: a contagem que sobra depois da virada (o contador recomeça dali).
- `rollover`: o número de virada.
- `rolloverCount`: quantas vezes o contador já virou.

### Quando

Quando uma inscrição, uma renovação ou um presente único leva o contador ao número de virada. Nada dispara quando o número de virada é 0.

### Observações

- O contador é mantido pelo Streamerz. Gift bombs contam pelos presentes individuais, não como um só.

## Broadcaster Event Sub Connected

- Classe: gatilho
- Código: 178
- Tipo: TwitchBroadcasterEventSubConnected
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: o login do streamer na Twitch

Dispara quando a conexão do Streamerz com os eventos da Twitch do streamer está de pé.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.

### Quando

Quando a sessão EventSub do streamer começa.

## Broadcaster Event Sub Disconnected

- Classe: gatilho
- Código: 179
- Tipo: TwitchBroadcasterEventSubDisconnected
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: o login do streamer na Twitch

Dispara quando a conexão com os eventos da Twitch do streamer cai, ou quando o Streamerz a fecha.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.

### Quando

Quando a conexão é perdida, ou quando o próprio Streamerz a desconecta.

## Bot Event Sub Connected

- Classe: gatilho
- Código: 184
- Tipo: TwitchBotEventSubConnected
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: o login na Twitch da conta do bot

Dispara quando a conexão do Streamerz com os eventos da Twitch da conta do bot está de pé.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- A conta do bot: `user`, `userName`, `userId`.

### Quando

Quando a sessão EventSub da conta do bot começa.

## Bot Event Sub Disconnected

- Classe: gatilho
- Código: 185
- Tipo: TwitchBotEventSubDisconnected
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: o login na Twitch da conta do bot

Dispara quando a conexão com os eventos da Twitch da conta do bot cai, ou quando o Streamerz a fecha.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- A conta do bot: `user`, `userName`, `userId`.

### Quando

Quando a conexão do bot é perdida, ou quando o próprio Streamerz a desconecta. Só quando há uma conta de bot definida.

## Chat Subscriber Mode On

- Classe: gatilho
- Código: 459
- Tipo: TwitchChatSubscriberModeOn
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o modo só para inscritos é ligado no chat.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- As configurações do chat depois da mudança: `emoteMode`, `followerMode`, `followerModeDuration` (minutos), `slowMode`, `slowModeWaitTime` (segundos), `subscriberOnly`, `uniqueMode`.

### Quando

Quando uma atualização das configurações do chat vinda da Twitch liga o modo só para inscritos. O Streamerz compara cada atualização com a anterior. A primeira atualização depois de conectar é comparada com todos os modos desligados.

## Chat Subscriber Mode Off

- Classe: gatilho
- Código: 460
- Tipo: TwitchChatSubscriberModeOff
- Categoria: Twitch/Subscriptions/Channel Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o modo só para inscritos é desligado no chat.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Subscriber Mode On.

### Quando

Quando uma atualização das configurações do chat desliga o modo só para inscritos. A primeira atualização depois de conectar é comparada com todos os modos desligados, como em Chat Subscriber Mode On.

## Prime Paid Upgrade

- Classe: gatilho
- Código: 477
- Tipo: TwitchPrimePaidUpgrade
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando uma inscrição Prime é trocada por uma paga.

### Campos

Nenhum.

### Argumentos

- O canal, o inscrito e o aviso, como em Sub.
- `upgradeTier` (o valor de nível da Twitch) e `upgradeTierString` (`tier 1`, `tier 2` ou `tier 3`).

### Quando

Quando a Twitch envia um aviso de troca de Prime no chat.

## Pay It Forward

- Classe: gatilho
- Código: 478
- Tipo: TwitchPayItForward
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando uma inscrição presenteada é passada adiante.

### Campos

Nenhum.

### Argumentos

- O canal, quem escreveu e o aviso, como em Sub.
- `gifterUser`, `gifterUserName`, `gifterUserId` e `anonymous`, como a Twitch os informou sobre quem presenteou.

### Quando

Quando a Twitch envia um aviso de Pay It Forward no chat.

## Gift Paid Upgrade

- Classe: gatilho
- Código: 479
- Tipo: TwitchGiftPaidUpgrade
- Categoria: Twitch/Subscriptions/Gift Subscriptions
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando uma inscrição presenteada é trocada por uma paga.

### Campos

Nenhum.

### Argumentos

- O canal, quem escreveu e o aviso, como em Sub.
- `gifterUser`, `gifterUserName`, `gifterUserId` e `anonymous`, como a Twitch os informou sobre quem presenteou.

### Quando

Quando a Twitch envia um aviso de Gift Paid Upgrade no chat.
