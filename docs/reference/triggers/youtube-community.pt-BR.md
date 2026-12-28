# YouTube / Community (gatilhos)

Emotes adicionados ou removidos do canal pelo BetterTTV e pelo 7TV, e as enquetes mostradas no chat ao vivo do YouTube.

## Seven TVEmote Added

- Classe: gatilho
- Código: 4023
- Tipo: YouTubeSevenTVEmoteAdded
- Categoria: YouTube/Community
- Requisitos: um canal do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um emote é adicionado ao conjunto do 7TV do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `emote` | O nome do emote. |
| `imageUrl` | A imagem do emote. |

### Quando

Quando o conjunto de emotes do 7TV do canal ganha um emote, enquanto a transmissão está no ar e uma ação usa este gatilho.

### Observações

- O Streamerz recebe as mudanças do serviço do 7TV por uma conexão própria, e reconecta depois de um minuto se ela cair.

## Seven TVEmote Removed

- Classe: gatilho
- Código: 4024
- Tipo: YouTubeSevenTVEmoteRemoved
- Categoria: YouTube/Community
- Requisitos: um canal do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um emote é removido do conjunto do 7TV do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `emote` | O nome do emote. |
| `imageUrl` | A imagem do emote. |

### Quando

Quando o conjunto de emotes do 7TV do canal perde um emote, enquanto a transmissão está no ar e uma ação usa este gatilho.

## Better TTVEmote Added

- Classe: gatilho
- Código: 4025
- Tipo: YouTubeBetterTTVEmoteAdded
- Categoria: YouTube/Community
- Requisitos: um canal do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um emote é adicionado ao conjunto do BetterTTV do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `emote` | O nome do emote. |
| `imageUrl` | A imagem do emote. |

### Quando

Quando o conjunto de emotes do BetterTTV do canal ganha um emote, enquanto a transmissão está no ar e uma ação usa este gatilho.

### Observações

- O Streamerz recebe as mudanças do serviço do BetterTTV por uma conexão própria, e reconecta depois de um minuto se ela cair.

## Better TTVEmote Removed

- Classe: gatilho
- Código: 4026
- Tipo: YouTubeBetterTTVEmoteRemoved
- Categoria: YouTube/Community
- Requisitos: um canal do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um emote é removido do conjunto do BetterTTV do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `emote` | O nome do emote. |
| `imageUrl` | A imagem do emote. |

### Quando

Quando o conjunto de emotes do BetterTTV do canal perde um emote, enquanto a transmissão está no ar e uma ação usa este gatilho.

## Poll Closed

- Classe: gatilho
- Código: 4027
- Tipo: YouTubePollClosed
- Categoria: YouTube/Community
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando uma enquete no chat é encerrada.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `panelId` | O ID do painel da enquete encerrada. |
| `poll.*`, `question` | O último estado da enquete que o Streamerz viu (veja Poll Started). |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Quando o YouTube fecha o painel da enquete. Só dispara quando o Streamerz viu uma enquete nesta sessão.

## Poll Started

- Classe: gatilho
- Código: 4028
- Tipo: YouTubePollStarted
- Categoria: YouTube/Community
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando uma enquete é mostrada no chat.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `poll.id` | O ID da enquete. |
| `poll.question`, `question` | A pergunta. |
| `poll.options.count` | O número de opções. |
| `poll.option0.text`, `poll.option1.text`... | O texto de cada opção, contando a partir de 0. |
| `poll.option0.votePercentage`, `poll.option0.voteRatio`, `poll.option0.votes`... | A parcela dos votos de cada opção, e a contagem dela. |
| `poll.totalVotes` | O número total de votos. |
| `poll.winningOption.text`, `poll.winningOption.votes` | A opção com mais votos. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Quando o YouTube mostra um novo painel de enquete no chat.

### Observações

- O YouTube informa a parcela de cada opção, não a contagem de votos. O Streamerz calcula cada valor `votes` a partir da parcela e do total, então essas contagens são estimativas.

## Poll Updated

- Classe: gatilho
- Código: 4029
- Tipo: YouTubePollUpdated
- Categoria: YouTube/Community
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando os votos da enquete na tela mudam.

### Campos

Nenhum.

### Argumentos

Os mesmos argumentos `poll.*` de Poll Started, para a enquete como está agora.

### Quando

Cada vez que o YouTube atualiza a enquete no chat.

### Observações

- As contagens de votos são calculadas a partir das parcelas, como descrito em Poll Started.
