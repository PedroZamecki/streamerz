# YouTube / Polls (subações)

Subações que criam uma enquete no chat ao vivo do YouTube e a encerram.

## Create Poll

- Classe: subação
- Código: 4011
- Tipo: YouTubeCreatePoll
- Categoria: YouTube/Polls
- Requisitos: um login no YouTube (o streamer)

Cria uma enquete no chat ao vivo da live. Cada linha das opções é uma resposta. Linhas em branco são puladas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| Pergunta | `question` | A pergunta da enquete. |
| Opções (uma por linha) | `options` | As respostas, uma por linha. |

### Argumentos

- `success`: verdadeiro quando o YouTube criou a enquete.
- `pollId`: o ID da nova enquete, quando foi criada.

### Observações

- O Streamerz lembra a enquete que criou, para End Poll encerrá-la. Só uma é lembrada: uma nova substitui a anterior.

## End Poll

- Classe: subação
- Código: 4012
- Tipo: YouTubeEndPoll
- Categoria: YouTube/Polls
- Requisitos: um login no YouTube (o streamer)

Encerra a última enquete criada pelo Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Não é usado. A enquete é a última que o Streamerz criou. |

### Argumentos

Nenhum valor definido.

### Observações

- Só enquetes criadas pelo Streamerz podem ser encerradas.
- O campo Transmissão é salvo, mas não é usado.

## Get Poll Results

- Classe: subação
- Código: 99665
- Tipo: YouTubeGetPollResults
- Categoria: YouTube/Polls
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login)

Entrega a enquete da live agora, com os votos até o momento, como o chat a mostra. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

Nenhum.

### Argumentos

- `pollFound`: verdadeiro quando há uma enquete na live agora.
- `poll.id`, `poll.question`, `question`, `poll.options.count`.
- `poll.option0.text`, `poll.option0.votePercentage`, `poll.option0.voteRatio`, `poll.option0.votes`, e o mesmo para cada opção, contando a partir de 0.
- `poll.totalVotes`, `poll.winningOption.text`, `poll.winningOption.votes`.

### Observações

- O YouTube informa a fatia de cada opção, não a contagem de votos, então cada `votes` é calculado a partir da fatia e do total.

