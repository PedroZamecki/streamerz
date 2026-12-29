# Twitch / Polls & Predictions (gatilhos)

Eventos das enquetes e dos palpites do canal, como o EventSub da Twitch os envia.

## Poll Created

- Classe: gatilho
- Código: 125
- Tipo: TwitchPollCreated
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Inicia quando uma enquete começa no canal.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `pollId`, `pollTitle`, `status`: o ID, o título e o status da enquete (`active` quando a Twitch não envia nenhum).
- `active`: true.
- `poll.Id`, `poll.Title`, `poll.StartedAt`, `poll.EndsAt`, `poll.Duration` (segundos), `poll.DurationRemaining` (segundos).
- `poll.votes`, `poll.rewardVotes`, `poll.totalVotes`, `poll.choices.count`: os totais.
- `poll.choice0.id`, `poll.choice0.title`, `poll.choice0.votes`, `poll.choice0.rewardVotes`, `poll.choice0.totalVotes`, e o mesmo com `choice1`, `choice2`... para cada opção.
- `poll._json`: tudo acima como um texto JSON.

### Quando

Quando uma enquete começa no canal (o evento de início de enquete da Twitch).

## Poll Updated

- Classe: gatilho
- Código: 126
- Tipo: TwitchPollUpdated
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Uma enquete em andamento tem novos números.

### Campos

Nenhum.

### Argumentos

O mesmo que Poll Created.

### Quando

Cada evento de progresso que a Twitch envia para uma enquete em andamento (o evento de progresso de enquete da Twitch).

### Observações

- Todo evento de progresso o dispara, então uma enquete pode dispará-lo várias vezes.

## Poll Completed

- Classe: gatilho
- Código: 127
- Tipo: TwitchPollCompleted
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Uma enquete terminou com o resultado final.

### Campos

Nenhum.

### Argumentos

O mesmo que Poll Created, com `active` falso, e:

- `poll.endedAt`: quando a enquete terminou.
- `poll.winningIndex`: a posição da opção vencedora.
- `poll.winningChoice.id`, `poll.winningChoice.title`: a opção vencedora.
- `poll.winningChoice.votes`: os votos dela, sem os votos com pontos de canal.
- `poll.winningChoice.rewardVotes`: os votos com pontos de canal.
- `poll.winningChoice.totalVotes`: todos os votos dela.

### Quando

Quando o evento de fim de enquete chega com um status diferente de `terminated` ou `archived`.

### Observações

- Vence a opção com mais votos, contando os votos com pontos de canal.

## Poll Terminated

- Classe: gatilho
- Código: 161
- Tipo: TwitchPollTerminated
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Uma enquete foi encerrada antes de o tempo acabar.

### Campos

Nenhum.

### Argumentos

O mesmo que Poll Completed.

### Quando

Quando o evento de fim de enquete tem o status `terminated`. Poll Completed não dispara nesse caso.

## Poll Archived

- Classe: gatilho
- Código: 473
- Tipo: TwitchPollArchived
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Uma enquete foi arquivada.

### Campos

Nenhum.

### Argumentos

O mesmo que Poll Completed.

### Quando

Quando o evento de fim de enquete tem o status `archived`. Poll Completed não dispara nesse caso.

## Prediction Created

- Classe: gatilho
- Código: 128
- Tipo: TwitchPredictionCreated
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um palpite começou e os espectadores podem apostar.

### Campos

Nenhum.

### Argumentos

- `broadcastUser`, `broadcastUserName`, `broadcastUserId`: o canal.
- `predictionId`, `predictionTitle`, `status`: o ID, o título e o status do palpite.
- `winningOutcomeId`: vazio até o palpite ser resolvido.
- `active`: verdadeiro enquanto o palpite está ativo.
- `prediction.Id`, `prediction.Title`, `prediction.Status`, `prediction.CreatedAt`: os detalhes do palpite.
- `prediction.PredictionWindow` (segundos): do início até o fechamento.
- `prediction.LockedAt`, `prediction.EndedAt`: quando foi fechado e quando terminou.
- `prediction.outcome0.id`, `prediction.outcome0.title`, `prediction.outcome0.color`, `prediction.outcome0.users`, `prediction.outcome0.points`, e o mesmo com `outcome1`, `outcome2`... para cada resultado.
- `prediction._json`: tudo acima como um texto JSON.

### Quando

Quando um palpite começa (o evento de início de palpite da Twitch).

## Prediction Updated

- Classe: gatilho
- Código: 129
- Tipo: TwitchPredictionUpdated
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um palpite em andamento tem novos números.

### Campos

Nenhum.

### Argumentos

O mesmo que Prediction Created.

### Quando

Cada evento de progresso que a Twitch envia para um palpite em andamento (o evento de progresso de palpite da Twitch).

## Prediction Locked

- Classe: gatilho
- Código: 132
- Tipo: TwitchPredictionLocked
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

As apostas em um palpite fecharam.

### Campos

Nenhum.

### Argumentos

O mesmo que Prediction Created.

### Quando

Quando chega o evento de fechamento de palpite (o prediction lock da Twitch).

## Prediction Completed

- Classe: gatilho
- Código: 130
- Tipo: TwitchPredictionCompleted
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um palpite terminou com um resultado.

### Campos

Nenhum.

### Argumentos

O mesmo que Prediction Created, com:

- `prediction.winningIndex`: a posição do resultado vencedor.
- `prediction.winningOutcome.id`, `prediction.winningOutcome.title`, `prediction.winningOutcome.color`, `prediction.winningOutcome.users`, `prediction.winningOutcome.points`: o resultado vencedor.

### Quando

Quando o evento de fim de palpite chega com um status diferente de `canceled`.

### Observações

- Os argumentos `prediction.winningOutcome.*` só são definidos quando o resultado vencedor está no evento.

## Prediction Canceled

- Classe: gatilho
- Código: 131
- Tipo: TwitchPredictionCanceled
- Categoria: Twitch/Polls & Predictions
- Requisitos: o login na Twitch do dono do canal (o login de um moderador não recebe nada aqui)

Um palpite foi cancelado antes de ser resolvido.

### Campos

Nenhum.

### Argumentos

O mesmo que Prediction Created.

### Quando

Quando o evento de fim de palpite tem o status `canceled`. Prediction Completed não dispara nesse caso.
