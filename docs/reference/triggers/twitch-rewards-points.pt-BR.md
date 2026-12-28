# Twitch / Rewards & Points (gatilhos)

Os eventos de Pontos do Canal da Twitch: recompensas personalizadas sendo criadas, alteradas e resgatadas, recompensas automáticas e
power-ups de Bits.

## Reward Redemption

- Classe: gatilho
- Código: 112
- Tipo: TwitchRewardRedemption
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch com o escopo `channel:read:redemptions` (a Twitch diz se a conta pode escutar)

Dispara quando um espectador resgata uma recompensa personalizada de Pontos do Canal. Um resgate sem texto aparece no chat como uma linha
(a imagem, o nome e o preço da recompensa); um com texto chega como uma mensagem do chat, que mostra a recompensa em cima.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal (encontradas quando conectado) ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o espectador que resgatou.
- `id`, `redemptionId`: o ID do resgate.
- `rewardId`, `rewardTitle`, `rewardName`, `rewardPrompt`, `rewardCost`: a recompensa.
- `userInput`, `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`: o que o espectador digitou, se a recompensa pedir
  isso.
- `status`, `rewardStatus`, `redeemedAt`: o status e a hora do resgate.
- `skipsQueue`, `requiresUserInput`, `maxPerStream`, `maxPerUserPerStream`, `globalCooldown`,
  `backgroundColor`: as configurações da recompensa.
- `rewardImage`, `rewardColor`: a imagem e a cor da recompensa, quando conhecidas.
- `counter`, `userCounter`: quantas vezes a recompensa foi resgatada, e por esta pessoa (contagens do Streamerz; Reset Reward Counter as zera).

### Quando

Quando a Twitch envia um evento de resgate adicionado para o canal.

### Observações

- As configurações da recompensa vêm do último evento de recompensa criada ou atualizada que o Streamerz viu nesta sessão.
  Até que um seja visto, elas faltam.

## Reward Created

- Classe: gatilho
- Código: 113
- Tipo: TwitchRewardCreated
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma recompensa personalizada de Pontos do Canal é criada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal (encontradas quando conectado) ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `rewardId`: o ID da recompensa.
- `rewardTitle`: o título da recompensa.
- `rewardCost`: o custo, em Pontos do Canal.
- `rewardPrompt`: o texto da recompensa.

### Quando

Quando a Twitch envia um evento de recompensa personalizada adicionada para o canal.

## Reward Updated

- Classe: gatilho
- Código: 114
- Tipo: TwitchRewardUpdated
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma recompensa personalizada de Pontos do Canal é alterada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal (encontradas quando conectado) ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

O mesmo que Reward Created.

### Quando

Quando a Twitch envia um evento de recompensa personalizada atualizada para o canal.

## Reward Redemption Updated

- Classe: gatilho
- Código: 171
- Tipo: TwitchRewardRedemptionUpdated
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando o status de um resgate muda na Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal (encontradas quando conectado) ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

O mesmo que Reward Redemption.

### Quando

Quando a Twitch envia um evento de resgate atualizado para o canal.

## Automatic Reward Redemption

- Classe: gatilho
- Código: 194
- Tipo: TwitchAutomaticRewardRedemption
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch com o escopo `channel:read:redemptions` (a Twitch diz se a conta pode escutar)

Dispara quando um espectador resgata uma das recompensas automáticas da Twitch, como destacar uma mensagem, desbloquear um emote
ou deixar um gigante. O chat a mostra como uma linha com o nome da recompensa, o preço e, no caso de um emote, a imagem dele
(um emote gigante é desenhado grande).

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o espectador que resgatou.
- `redemptionId`: o ID do resgate.
- `rewardType`: o tipo de recompensa automática.
- `rewardCost`: o custo, em Pontos do Canal.
- `userInput`: o texto que o espectador enviou junto.
- `unlockedEmoteId`, `unlockedEmoteName`, `unlockedEmoteUrl`: o emote desbloqueado, quando a recompensa desbloqueia um.
- `gigantifiedEmoteId`, `gigantifiedEmoteName`, `gigantifiedEmoteUrl`: o emote, quando a recompensa deixa um
  gigante. O endereço é a imagem grande do emote.

### Quando

Quando a Twitch envia um evento de resgate de recompensa automática adicionado para o canal.

## Power Up Redemption

- Classe: gatilho
- Código: 196
- Tipo: TwitchPowerUpRedemption
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch com o escopo `bits:read` (a Twitch diz se a conta pode escutar)

Dispara quando um espectador usa um power-up de Bits (um efeito de mensagem, um emote gigante ou uma comemoração na tela). O
chat o mostra como uma linha com o que foi usado e os Bits que custou.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o espectador que usou o power-up.
- `bits`: os Bits gastos.
- `powerUpType`: o tipo de power-up.
- `emoteId`, `emoteName`, `emoteUrl`: o emote, quando o power-up é um emote.
- `messageEffectId`: o efeito de mensagem, quando o power-up é um.
- `message`: a mensagem que o espectador enviou junto.

### Quando

Quando a Twitch envia um evento de Bits usados que é um power-up. Cheers enviados em uma mensagem do chat não o disparam.

## Custom Power Up Redemption

- Classe: gatilho
- Código: 496
- Tipo: TwitchCustomPowerUpRedemption
- Categoria: Twitch/Rewards & Points
- Requisitos: um login na Twitch com o escopo `bits:read` (a Twitch diz se a conta pode escutar)

Dispara quando um espectador usa um dos power-ups de Bits do próprio canal. O chat o mostra como uma linha com o título e os
Bits que custou.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o espectador que usou o power-up.
- `bits`: os Bits gastos.
- `powerUpTitle`: o título do power-up.
- `rewardId`: o ID de recompensa do power-up.
- `message`: a mensagem que o espectador enviou junto.

### Quando

Quando a Twitch envia um evento de Bits usados que é um power-up personalizado.
