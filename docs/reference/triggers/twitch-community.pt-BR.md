# Twitch / Community (gatilhos)

Os eventos de comunidade da Twitch: raids, Hype Trains, intervalos de anúncios, campanhas e metas de caridade, pirâmides, mudanças
de emotes e os termos bloqueados e permitidos do chat.

## Raid

- Classe: gatilho
- Código: 107
- Tipo: TwitchRaid
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando outro canal faz um raid neste. Os raids que este canal envia são o gatilho Raid Send.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o canal que fez o raid (`userType` é `twitch`).
- `viewers`: o número de espectadores que o raid traz.
- `profileImageUrl`: a foto do canal que fez o raid.

### Quando

Quando o chat do canal recebe um aviso de raid chegando. Um raid que chega por um chat compartilhado
dispara a versão de chat compartilhado deste gatilho no lugar.

## Hype Train Start

- Classe: gatilho
- Código: 108
- Tipo: TwitchHypeTrainStart
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um Hype Train começa.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `id`, `level`, `total`, `progress`, `goal`, `percent`, `percentDecimal`, `startedAt`: os valores do trem
  como a Twitch os envia.
- `trainType`, `isGoldenKappaTrain`, `isTreasureTrain`: o tipo de trem.
- `isSharedTrain`, `isInSharedChat`: se o trem roda em um chat compartilhado.

### Quando

Quando a Twitch envia o evento de início do Hype Train do canal.

## Hype Train Update

- Classe: gatilho
- Código: 109
- Tipo: TwitchHypeTrainUpdate
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara cada vez que um Hype Train recebe novas contribuições.

### Campos

Nenhum.

### Argumentos

O mesmo que Hype Train Start (`broadcastUser`, `broadcastUserName`, `broadcastUserId`, `id`, `level`,
`total`, `progress`, `goal`, `percent`, `percentDecimal`, `startedAt`, `trainType` e os outros valores do trem).

### Quando

Quando a Twitch envia um evento de progresso do Hype Train. Dispara antes de Hype Train Level Up quando o nível sobe.

## Hype Train Level Up

- Classe: gatilho
- Código: 110
- Tipo: TwitchHypeTrainLevelUp
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um Hype Train chega a um nível mais alto.

### Campos

Nenhum.

### Argumentos

O mesmo que Hype Train Start, e `prevLevel`: o nível em que o trem estava antes.

### Quando

Quando um evento de progresso do Hype Train mostra um nível mais alto que o último visto pelo Streamerz, e o trem
já estava em andamento (o último nível era maior que 0). Dispara logo depois de Hype Train Update para o mesmo evento.

## Hype Train End

- Classe: gatilho
- Código: 111
- Tipo: TwitchHypeTrainEnd
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um Hype Train termina.

### Campos

Nenhum.

### Argumentos

O mesmo que Hype Train Start.

### Quando

Quando a Twitch envia o evento de fim do Hype Train do canal.

## Ad Run

- Classe: gatilho
- Código: 139
- Tipo: TwitchAdRun
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um intervalo de anúncios começa no canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `duration`, `length`, `adLength`: a duração do intervalo, em segundos.
- `adLengthMs`: a mesma duração em milissegundos.
- `isAutomatic`, `adScheduled`: se a Twitch começou o intervalo pela própria programação.
- `startedAt`: quando o intervalo começou.

### Quando

Quando a Twitch envia o evento de início de intervalo de anúncios do canal. Upcoming Ad dispara antes dele.

## Charity Donation

- Classe: gatilho
- Código: 141
- Tipo: TwitchCharityDonation
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando alguém doa para a campanha de caridade do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: quem doou.
- `amount`: a doação, como a Twitch a envia (na menor unidade da moeda).
- `charity.id`, `charity.campaignId`, `charity.name`, `charity.description`, `charity.logo`,
  `charity.website`, `charity.startedAt`, `charity.stoppedAt`: a campanha.
- `charity.amount.value`, `charity.amount.valueMinor`, `charity.amount.currency`: a doação na unidade
  principal (`value`), na menor unidade (`valueMinor`) e a moeda.
- `charity.currentAmount.*` e `charity.targetAmount.*`: o valor arrecadado e a meta, com as mesmas três
  chaves cada.

### Quando

Quando a Twitch envia o evento de doação da campanha de caridade.

## Charity Started

- Classe: gatilho
- Código: 146
- Tipo: TwitchCharityStarted
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma campanha de caridade começa no canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `charityName`: o nome da instituição.
- `charity.*`: os valores da campanha, como em Charity Donation.

### Quando

Quando a Twitch envia o evento de início da campanha de caridade.

## Charity Progress

- Classe: gatilho
- Código: 147
- Tipo: TwitchCharityProgress
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando o total de uma campanha de caridade muda.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `currentAmount`, `targetAmount`: o valor arrecadado e a meta, como a Twitch os envia (na menor unidade
  da moeda).
- `charity.*`: os valores da campanha, como em Charity Donation.

### Quando

Quando a Twitch envia o evento de progresso da campanha de caridade.

## Charity Completed

- Classe: gatilho
- Código: 142
- Tipo: TwitchCharityCompleted
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma campanha de caridade para.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `charity.*`: os valores da campanha, como em Charity Donation.

### Quando

Quando a Twitch envia o evento de parada da campanha de caridade. O Streamerz o considera o fim da campanha.

## Goal Begin

- Classe: gatilho
- Código: 148
- Tipo: TwitchGoalBegin
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma meta começa no canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `goalId`, `goalType`, `goalDescription`, `currentAmount`, `targetAmount`, `startedAt`, `endedAt`: a meta,
  como a Twitch os envia.
- `goal.id`, `goal.type`, `goal.description`, `goal.currentAmount`, `goal.targetAmount`, `goal.startedAt`,
  `goal.endedAt`: os mesmos valores com o prefixo `goal.`.

### Quando

Quando a Twitch envia o evento de início da meta.

## Goal Progress

- Classe: gatilho
- Código: 149
- Tipo: TwitchGoalProgress
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando o valor de uma meta muda.

### Campos

Nenhum.

### Argumentos

O mesmo que Goal Begin.

### Quando

Quando a Twitch envia o evento de progresso da meta.

## Goal End

- Classe: gatilho
- Código: 150
- Tipo: TwitchGoalEnd
- Categoria: Twitch/Community/Charity & Goals
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando uma meta termina.

### Campos

Nenhum.

### Argumentos

O mesmo que Goal Begin.

### Quando

Quando a Twitch envia o evento de fim da meta. Só o evento de fim da meta o dispara.

## Raid Start

- Classe: gatilho
- Código: 158
- Tipo: TwitchRaidStart
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um raid que o Streamerz começou é aceito pela Twitch.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `raidUser`, `raidUserName`, `raidUserId`: o canal que está recebendo o raid.
- `raidUserProfileImageURL`, `raidUserProfileImageEscaped`: o endereço da foto desse canal, puro e com escape.
- `viewers`: quantos espectadores vão junto (a contagem ao vivo quando o raid começa).

### Quando

Quando a subação Start Raid dá certo.

## Raid Send

- Classe: gatilho
- Código: 159
- Tipo: TwitchRaidSend
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando este canal faz um raid em outro.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `viewers`: o número de espectadores enviados.
- `raidUser`, `raidUserName`, `raidUserId`, `raidUserProfileImageURL`, `raidUserProfileImageEscaped`: o
  canal que recebeu o raid.

### Quando

Quando a Twitch envia um evento de raid que parte deste canal. Raids enviados a este canal são ignorados aqui
(veja Raid).

## Raid Cancelled

- Classe: gatilho
- Código: 160
- Tipo: TwitchRaidCancelled
- Categoria: Twitch/Community/Hype Train & Raids
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando um raid é cancelado pelo Streamerz.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `raidUser`, `raidUserName`, `raidUserId`, `raidUserProfileImageURL`, `raidUserProfileImageEscaped`: o
  o canal que receberia o raid, quando o Streamerz viu o raid começar nesta sessão.

### Quando

Quando a subação Cancel Raid dá certo.

## Pyramid Success

- Classe: gatilho
- Código: 162
- Tipo: TwitchPyramidSuccess
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um chat da Twitch conectado

Dispara quando uma pirâmide no chat é completada.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem montou a pirâmide.
- `pyramidWidth`: a linha mais larga da pirâmide.
- `pyramidEmote`: a palavra de que a pirâmide é feita.
- `totalPyramids`: quantas pirâmides este usuário completou nesta sessão.

### Quando

Quando alguém envia uma única palavra, depois duas, depois três e assim por diante até a linha mais larga, e então volta
descendo até uma. A linha mais larga precisa ser pelo menos 3. Uma mensagem de qualquer outra pessoa no meio quebra a pirâmide
e dispara Pyramid Broken no lugar.

## Pyramid Broken

- Classe: gatilho
- Código: 163
- Tipo: TwitchPyramidBroken
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um chat da Twitch conectado

Dispara quando alguém quebra uma pirâmide que está sendo montada no chat.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem quebrou a pirâmide.
- `pyramidWidth`: a linha mais larga alcançada.
- `pyramidEmote`: a palavra de que a pirâmide era feita.
- `pyramidOwnerId`, `pyramidOwnerUsername`, `pyramidOwnerDisplayName`: quem a estava montando.
- `totalPyramidsBroken`: quantas pirâmides quem quebrou já quebrou nesta sessão.

### Quando

Quando chega a mensagem de outro usuário enquanto uma pirâmide já alcançou pelo menos a largura 2.

## Seven TVEmote Added

- Classe: gatilho
- Código: 180
- Tipo: TwitchSevenTVEmoteAdded
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele (a observação de emotes roda enquanto a Twitch está
  conectada)

Dispara quando um emote é adicionado ao conjunto de emotes do 7TV do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: a imagem do emote.

### Quando

Quando o 7TV informa um emote adicionado ao conjunto do canal. O Streamerz só escuta o socket de eventos do 7TV enquanto
uma ação usa este gatilho.

## Better TTVEmote Added

- Classe: gatilho
- Código: 182
- Tipo: TwitchBetterTTVEmoteAdded
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele (a observação de emotes roda enquanto a Twitch está
  conectada)

Dispara quando um emote é adicionado aos emotes do BetterTTV do canal.

### Campos

Nenhum.

### Argumentos

- `emote`: o nome do emote.
- `imageUrl`: a imagem do emote.

### Quando

Quando o BetterTTV informa um emote adicionado ao canal. O Streamerz só escuta o socket de eventos do BetterTTV enquanto
uma ação usa este gatilho.

## Upcoming Ad

- Classe: gatilho
- Código: 186
- Tipo: TwitchUpcomingAd
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara uma vez quando faltam 5 minutos ou menos para o próximo intervalo de anúncios.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `minutes`: os minutos que faltam para o anúncio.
- `nextAdAt`: quando o anúncio está previsto, como a Twitch envia.
- `snoozesLeft`: quantos adiamentos restam.
- `adLength`: a duração do anúncio, em segundos.

### Quando

O Streamerz consulta a programação uma vez por minuto, enquanto a Twitch está conectada, a live está no ar e uma ação usa
este gatilho. Dispara uma vez para cada anúncio programado, quando o tempo restante é de 5 minutos ou menos.

### Observações

- Um adiamento move o anúncio, então dispara de novo para o novo horário quando ele estiver a 5 minutos.

## Blocked Terms Added

- Classe: gatilho
- Código: 465
- Tipo: TwitchBlockedTermsAdded
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando alguém adiciona termos aos termos bloqueados do canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `moderatorId`: o ID do moderador.
- `moderatorUsername`: o nome de exibição do moderador.
- `moderatorDisplayName`: o login do moderador.
- `termCount`: quantos termos foram adicionados.
- `term.[0]`, `term.[1]`...: cada termo, pela posição.
- `fromAutomod`: se o AutoMod adicionou os termos.
- `createdAt`: quando a mudança foi feita.

### Quando

Quando a Twitch envia uma atualização de termos do automod com a ação de adicionar bloqueado.

## Permitted Terms Added

- Classe: gatilho
- Código: 469
- Tipo: TwitchPermittedTermsAdded
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: um login na Twitch que seja o dono do canal ou um moderador dele

Dispara quando alguém adiciona termos aos termos permitidos do canal.

### Campos

Nenhum.

### Argumentos

O mesmo que Blocked Terms Added.

### Quando

Quando a Twitch envia uma atualização de termos do automod com a ação de adicionar permitido.

## Watch Streak

- Classe: gatilho
- Código: 472
- Tipo: TwitchWatchStreak
- Categoria: Twitch/Community/Ads & Milestones
- Requisitos: nada além do chat (um marco de sequência de um espectador é um aviso do chat, lido com ou sem login)

Dispara quando um espectador compartilha um marco de sequência no chat. O chat o mostra como uma linha com a sequência.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `user`, `userName`, `userId`, `userType`: o espectador.
- `streak`: quantas lives seguidas a pessoa assistiu.
- `pointsAwarded`: os Pontos do Canal que isso deu a ela.
- `systemMessage`: as palavras da própria Twitch para isso.

### Quando

Quando a Twitch envia uma notificação de chat do tipo sequência assistida (EventSub), ou o aviso `viewermilestone`
(chat anônimo).
