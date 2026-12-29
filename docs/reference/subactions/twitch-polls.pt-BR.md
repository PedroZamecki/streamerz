# Twitch / Polls (subações)

Enquetes da Twitch no canal: começar, encerrar, arquivar ou ler a que está rodando. As enquetes são do dono do canal, então a conta conectada precisa ser a do dono.

## Create Poll

- Classe: subação
- Código: 561
- Tipo: TwitchCreatePoll
- Categoria: Twitch/Polls
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Começa uma enquete no canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | A pergunta da enquete. |
| Duração (segundos) | `duration` | Um número inteiro. |
| Pontos por voto | `channelPointsPerVote` | Um número inteiro. |
| Opções (uma por linha) | `choices` | Uma opção por linha. |

### Argumentos

- `success`: verdadeiro quando a Twitch criou a enquete, falso caso contrário.
- `pollId`: o ID da nova enquete (só quando foi criada).

### Observações

- A duração fica entre 15 e 1800 segundos.
- A votação com pontos de canal é ligada quando os pontos por voto são maiores que 0.
- Variáveis como `%user%` no título e nas opções são preenchidas primeiro.

## Terminate Active Poll

- Classe: subação
- Código: 562
- Tipo: TwitchTerminateActivePoll
- Categoria: Twitch/Polls
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Encerra a enquete ativa antes da hora.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Age na enquete mais nova ainda ativa. Quando não há nenhuma, nada acontece e um erro vai para o registro.

## Archive Active Poll

- Classe: subação
- Código: 563
- Tipo: TwitchArchiveActivePoll
- Categoria: Twitch/Polls
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Define a enquete ativa como arquivada na Twitch.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Age na enquete mais nova ainda ativa. Quando não há nenhuma, nada acontece e um erro vai para o registro.

## Get Active Poll

- Classe: subação
- Código: 566
- Tipo: TwitchGetActivePoll
- Categoria: Twitch/Polls
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Lê a enquete que está rodando, se houver.

### Campos

Nenhum.

### Argumentos

- `active`: verdadeiro quando há uma enquete rodando, falso caso contrário.

Quando há uma enquete rodando, também:

- `poll.Id`, `poll.Title`, `poll.StartedAt`, `poll.EndsAt`, `poll.Duration` (segundos).
- `poll.DurationRemaining`: segundos restantes (nunca abaixo de 0).
- `poll.choices.count`: o número de opções.
- `poll.votes`: votos dados com votos, não com pontos de canal.
- `poll.rewardVotes`: votos dados com pontos de canal.
- `poll.totalVotes`: os dois somados.
- Para cada opção, contando a partir de 0: `poll.choice0.id`, `poll.choice0.title`, `poll.choice0.votes`, `poll.choice0.rewardVotes` e `poll.choice0.totalVotes` (depois `poll.choice1.` e assim por diante).

### Observações

- Uma enquete que acabou não é devolvida. Só uma ativa.
