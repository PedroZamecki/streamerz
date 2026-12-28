# Twitch / Chat (gatilhos)

O que acontece no chat de um canal da Twitch: mensagens, cheers, sussurros, anúncios, mensagens apagadas e os modos do chat.

## Cheer

- Classe: gatilho
- Código: 102
- Tipo: TwitchCheer
- Categoria: Twitch/Chat/Bits & Cheers
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando uma mensagem do chat chega com Bits.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- Quem escreveu: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- A mensagem: `message`, `msgId`, `color`, `role`, `bits` (quantos Bits foram dados), `messageType`, `isHighlight`, `isReply`.

### Quando

Em cada mensagem do chat com pelo menos um Bit. Chat Message dispara primeiro para a mesma mensagem.

### Observações

- O formulário não tem campo para isso, mas um gatilho salvo pode ter `bitsMin` e `bitsMax` (0 significa sem limite). Aí só cheers nessa faixa o disparam.

## Reward Deleted

- Classe: gatilho
- Código: 115
- Tipo: TwitchRewardDeleted
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: o login na Twitch do streamer (os pontos de canal são do dono)

Dispara quando uma recompensa personalizada de pontos de canal é apagada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- A recompensa, como a Twitch enviou: `rewardId`, `rewardTitle`, `rewardCost`, `rewardPrompt`.

### Quando

Quando a Twitch avisa que uma recompensa personalizada foi removida.

## Whisper

- Classe: gatilho
- Código: 119
- Tipo: TwitchWhisper
- Categoria: Twitch/Chat/Special Messages
- Requisitos: um login na Twitch (a conta que recebeu o sussurro)

Dispara quando chega um sussurro na Twitch para uma conta que não é o bot.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- Quem enviou: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- O texto: `message`, `messageStripped`.

### Quando

Quando um sussurro chega para uma conta que não é a do bot. Sussurros para o bot disparam Bot Whisper no lugar.

## First Words

- Classe: gatilho
- Código: 120
- Tipo: TwitchFirstWord
- Categoria: Twitch/Chat/Special Messages
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara na primeira vez que um usuário escreve na live.

### Campos

Nenhum.

### Argumentos

- O canal, quem escreveu e a mensagem, como em Cheer.
- `firstMessage` (verdadeiro) e `first_words` (verdadeiro).

### Quando

Na primeira mensagem de um usuário depois que o Streamerz limpou pela última vez a lista de quem já escreveu. A lista é limpa quando a live entra no ar, mas só se a configuração `first_words_auto_reset` da Twitch estiver ligada.

### Observações

- Um gatilho salvo pode ter `userLogon` para disparar só para um login. Vazio significa qualquer usuário.

## Chat Message

- Classe: gatilho
- Código: 133
- Tipo: TwitchChatMessage
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara em toda mensagem comum enviada no chat da Twitch.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- Quem escreveu: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- A mensagem: `message`, `messageStripped`, `messageCheermotesStripped`, `msgId`, `bits`, `role`, `color`, `colorR`, `colorG`, `colorB`, `emoteCount`, `emotes`, `messageType`, `isHighlight`, `isAction`, `internal`, `isReply`.
- Quando responde a outra mensagem: `reply.msgId`, `reply.userId`, `reply.userLogin`, `reply.userName`, `reply.msgBody`.

### Quando

Em cada mensagem do chat que o canal recebe.

### Observações

- Um gatilho salvo pode ter `contains`. Aí só mensagens com esse texto o disparam (maiúsculas não importam). O formulário não tem campo para isso.

## Chat Message Deleted

- Classe: gatilho
- Código: 135
- Tipo: TwitchChatMessageDeleted
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando uma mensagem do chat é apagada.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- O autor da mensagem apagada: `user`, `userName`, `userId`.
- `targetMessageId` (o ID da mensagem) e `message` (o texto dela).

### Quando

Quando a Twitch avisa que uma mensagem do chat foi apagada.

### Observações

- `message` fica vazio para uma mensagem que o Streamerz não viu. Ele guarda as últimas 200 mensagens que viu desde que conectou.
- O Streamerz também remove a mensagem da própria tela de chat.

## Announcement

- Classe: gatilho
- Código: 138
- Tipo: TwitchAnnouncement
- Categoria: Twitch/Chat/Special Messages
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um anúncio de chat é enviado no canal.

### Campos

Nenhum.

### Argumentos

- O canal, quem enviou e a mensagem, como em Cheer.
- `announceColor` (a cor que a Twitch deu, `PRIMARY` se nenhuma).
- `systemMessage` (o texto da Twitch para o aviso) e `anonymous`.

### Quando

Quando a Twitch envia um aviso de anúncio no chat.

## Bot Whisper

- Classe: gatilho
- Código: 140
- Tipo: TwitchBotWhisper
- Categoria: Twitch/Chat/Special Messages
- Requisitos: o login na Twitch da conta do bot

Dispara quando um sussurro é enviado para a conta do bot.

### Campos

Nenhum.

### Argumentos

O mesmo que Whisper.

### Quando

Quando um sussurro chega para a conta do bot.

## Coin Cheer

- Classe: gatilho
- Código: 143
- Tipo: TwitchCoinCheer
- Categoria: Twitch/Chat/Bits & Cheers
- Requisitos: nada ainda (nunca dispara)

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

## Chat Cleared

- Classe: gatilho
- Código: 157
- Tipo: TwitchChatCleared
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um moderador limpa o chat inteiro.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.

### Quando

Quando a Twitch avisa que o chat foi limpo.

## Hype Chat

- Classe: gatilho
- Código: 170
- Tipo: TwitchHypeChat
- Categoria: Twitch/Chat/Bits & Cheers
- Requisitos: nada ainda (nunca dispara)

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

## Hype Chat Level

- Classe: gatilho
- Código: 172
- Tipo: TwitchHypeChatLevel
- Categoria: Twitch/Chat/Bits & Cheers
- Requisitos: nada ainda (nunca dispara)

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

## Chat Slow Mode On

- Classe: gatilho
- Código: 456
- Tipo: TwitchChatSlowModeOn
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o modo lento é ligado no chat.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- As configurações do chat depois da mudança: `emoteMode`, `followerMode`, `followerModeDuration` (minutos), `slowMode`, `slowModeWaitTime` (segundos), `subscriberOnly`, `uniqueMode`.

### Quando

Quando uma atualização das configurações do chat vinda da Twitch liga o modo lento. O Streamerz compara cada atualização com a anterior. A primeira atualização depois de conectar é comparada com todos os modos desligados.

## Chat Slow Mode Off

- Classe: gatilho
- Código: 457
- Tipo: TwitchChatSlowModeOff
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o modo lento é desligado no chat.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Slow Mode On.

### Quando

Quando uma atualização das configurações do chat desliga o modo lento. A primeira atualização depois de conectar é comparada com todos os modos desligados, como em Chat Slow Mode On.

## Chat Slow Mode Changed

- Classe: gatilho
- Código: 458
- Tipo: TwitchChatSlowModeChanged
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando o modo lento é ligado ou desligado, ou o tempo de espera dele muda.

### Campos

Nenhum.

### Argumentos

O mesmo que Chat Slow Mode On.

### Quando

Quando uma atualização das configurações do chat liga ou desliga o modo lento, ou muda o tempo de espera com o modo lento ligado.

### Observações

- Ligar o modo lento dispara Chat Slow Mode On e este.

## Blocked Terms Deleted

- Classe: gatilho
- Código: 466
- Tipo: TwitchBlockedTermsDeleted
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch que modera o canal (o streamer ou um moderador)

Dispara quando termos são removidos da lista de termos bloqueados.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- O moderador que fez isso: `moderatorId`, `moderatorUsername`, `moderatorDisplayName`.
- `termCount` (quantos termos), `term.[i]` (cada termo, como a Twitch enviou), `fromAutomod` e `createdAt`.

### Quando

Quando a Twitch avisa que termos foram removidos da lista de bloqueados.

### Observações

- `moderatorUsername` contém o nome de exibição do moderador e `moderatorDisplayName` o login. É o contrário do que os nomes dizem, e é mantido assim por causa dos nomes do Streamer.bot.

## Permitted Terms Deleted

- Classe: gatilho
- Código: 470
- Tipo: TwitchPermittedTermsDeleted
- Categoria: Twitch/Chat/Messages & Modes
- Requisitos: um login na Twitch que modera o canal (o streamer ou um moderador)

Dispara quando termos são removidos da lista de termos permitidos.

### Campos

Nenhum.

### Argumentos

O mesmo que Blocked Terms Deleted.

### Quando

Quando a Twitch avisa que termos foram removidos da lista de permitidos.

### Observações

- Os nomes `moderatorUsername` e `moderatorDisplayName` estão trocados, como em Blocked Terms Deleted.

## Bits Badge Tier

- Classe: gatilho
- Código: 480
- Tipo: TwitchBitsBadgeTier
- Categoria: Twitch/Chat/Bits & Cheers
- Requisitos: um login na Twitch (com qualquer papel no canal)

Dispara quando um espectador ganha um nível de emblema de Bits.

### Campos

Nenhum.

### Argumentos

- O canal: `broadcastUser`, `broadcastUserName`, `broadcastUserId`.
- O espectador: `user`, `userName`, `userId`, `isSubscribed`, `isModerator`, `isVip`, `badges`, `badgeCount`.
- O aviso: `message`, `systemMessage`, `anonymous`.
- `tier`: o nível do emblema de Bits, como a Twitch enviou.

### Quando

Quando a Twitch envia um aviso de nível de emblema de Bits no chat. Não vale para avisos de outro canal em uma sessão de chat compartilhado.
