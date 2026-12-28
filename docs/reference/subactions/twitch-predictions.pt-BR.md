# Twitch / Predictions (subações)

Palpites (predictions) da Twitch no canal: ler o que está rodando, começar, cancelar ou travar e encerrar com o resultado vencedor. Os palpites são do dono do canal, então a conta conectada precisa ser a do dono.

## Get Active Prediction

- Classe: subação
- Código: 567
- Tipo: TwitchGetActivePrediction
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Lê o palpite que está rodando, se houver.

### Campos

Nenhum.

### Argumentos

- `active`: verdadeiro quando há um palpite rodando, falso caso contrário.

Quando há um palpite rodando, também:

- `prediction.Id`, `prediction.Title`, `prediction.Status`, `prediction.CreatedAt`, `prediction.PredictionWindow`.
- Para cada resultado, contando a partir de 0: `prediction.outcome0.id`, `prediction.outcome0.title`, `prediction.outcome0.color`, `prediction.outcome0.users` e `prediction.outcome0.points` (depois `prediction.outcome1.` e assim por diante).

### Observações

- Só um palpite ativo é devolvido.

## Create Prediction

- Classe: subação
- Código: 568
- Tipo: TwitchCreatePrediction
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Começa um palpite no canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | A pergunta do palpite. |
| Janela do palpite (segundos) | `predictionWindow` | Um número inteiro. |
| Resultados (um por linha) | `outcomes` | Um resultado por linha. |

### Argumentos

- `success`: verdadeiro quando a Twitch criou o palpite, falso caso contrário.
- `prediction.Id`: o ID do novo palpite (só quando foi criado).

### Observações

- A janela fica entre 30 e 1800 segundos.
- Variáveis como `%user%` no título e nos resultados são preenchidas primeiro.

## Cancel Active Prediction

- Classe: subação
- Código: 569
- Tipo: TwitchCancelActivePrediction
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Cancela o palpite que está rodando.

### Campos

Nenhum.

### Argumentos

- `active`: verdadeiro quando um palpite foi encontrado, falso caso contrário.
- `cancelled`: verdadeiro depois que a Twitch o cancelou.
- Os valores `prediction.*` do palpite (os mesmos de Get Active Prediction).

### Observações

- Age no primeiro palpite ativo ou travado. Quando não há nenhum, um erro vai para o registro.

## Lock Active Prediction

- Classe: subação
- Código: 570
- Tipo: TwitchLockActivePrediction
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Trava o palpite ativo, para não entrarem mais votos.

### Campos

Nenhum.

### Argumentos

- `active`: verdadeiro quando um palpite ativo foi encontrado, falso caso contrário.
- `locked`: verdadeiro depois que a Twitch o travou.
- Os valores `prediction.*` do palpite (os mesmos de Get Active Prediction).

### Observações

- Só age em um palpite ativo. Um travado não é travado de novo. Quando não há nenhum, um erro vai para o registro.

## Resolve Last Prediction

- Classe: subação
- Código: 571
- Tipo: TwitchResolveLastPrediction
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Encerra o palpite com o resultado vencedor, escolhido pela posição.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Posição do resultado vencedor | `winningIndex` | Um número inteiro, contado a partir de 0. |

### Argumentos

- `success`: verdadeiro depois que o palpite é encerrado, falso caso contrário.
- `active` e os valores `prediction.*` do palpite.
- `prediction.winningIndex`: a posição do resultado vencedor.
- `prediction.winningOutcome.id`, `.title`, `.color`, `.users` e `.points`: o resultado vencedor.

### Observações

- O índice é contado a partir de 0, então o primeiro resultado é 0. Um valor vazio significa 0.
- Age no primeiro palpite ativo ou travado.
- Quando o índice não é de um resultado, nada é encerrado e `success` fica falso.

## Resolve Last Prediction By Title

- Classe: subação
- Código: 572
- Tipo: TwitchResolveLastPredictionByTitle
- Categoria: Twitch/Predictions
- Requisitos: um login na Twitch. A Twitch decide quem pode fazer isso em um canal (o guia dela diz que moderadores e editores gerenciam enquetes; a referência da chamada diz o streamer); se ela recusar, a resposta é registrada

Encerra o palpite com o resultado vencedor, escolhido pelo título.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título do resultado vencedor | `outcomeTitle` | O título do resultado. |

### Argumentos

Os mesmos de Resolve Last Prediction.

### Observações

- O título é comparado sem diferenciar maiúsculas e minúsculas.
- Age no primeiro palpite ativo ou travado.
- Quando nenhum resultado tem esse título, nada é encerrado e `success` fica falso.
