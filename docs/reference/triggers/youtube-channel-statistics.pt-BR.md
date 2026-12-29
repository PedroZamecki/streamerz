# YouTube / Channel & Statistics (gatilhos)

Números e mudanças do canal e da transmissão ao vivo: estatísticas, espectadores, novos inscritos e as primeiras mensagens dos espectadores.

## Statistics Updated

- Classe: gatilho
- Código: 4012
- Tipo: YouTubeStatisticsUpdated
- Categoria: YouTube/Channel & Statistics
- Requisitos: um login no YouTube (o streamer, senão o bot) e uma transmissão ao vivo.

Dispara com os números da transmissão ao vivo: curtidas, visualizações e as outras contagens.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `likeCount`, `dislikeCount` | As curtidas e as descurtidas. |
| `viewCount` | As visualizações. |
| `favoriteCount` | As vezes que foi salvo como favorito. |
| `commentCount` | O número de comentários. |
| `concurrentViewers` | Os espectadores assistindo agora. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Uma vez por minuto enquanto a transmissão está no ar, mas só quando uma ação usa este gatilho.

### Observações

- O Streamerz lê os números da YouTube Data API, então precisa de um login no YouTube. Sem ele, nada dispara.

## First Words

- Classe: gatilho
- Código: 4016
- Tipo: YouTubeFirstWords
- Categoria: YouTube/Channel & Statistics
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara na primeira mensagem que um espectador escreve no chat do canal.

### Campos

Nenhum.

### Argumentos

Os mesmos argumentos de Message (veja YouTube / Chat & Super Chats), para aquela mensagem.

### Quando

Na primeira mensagem de um espectador que o Streamerz vê desde que começou a contar. Dispara logo antes de Message para a mesma mensagem.

### Observações

- O Streamerz guarda a lista de espectadores que escreveram no chat. A lista é limpa quando o canal do YouTube é trocado, ou quando o cache de primeiras palavras é limpo pela API.

## Present Viewers

- Classe: gatilho
- Código: 4017
- Tipo: YouTubePresentViewers
- Categoria: YouTube/Channel & Statistics
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara a cada cinco minutos com os espectadores que escreveram no chat recentemente.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `users` | Os espectadores que escreveram nos últimos 10 minutos, como uma lista. Cada um tem `userId`, `userName` e `user`. |
| `isLive` | Sempre ligado. |
| `isTest` | Sempre desligado. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

A cada cinco minutos enquanto a transmissão está no ar, mas só quando uma ação usa este gatilho. Dispara mesmo quando a lista está vazia.

## New Subscriber

- Classe: gatilho
- Código: 4018
- Tipo: YouTubeNewSubscriber
- Categoria: YouTube/Channel & Statistics
- Requisitos: um login no YouTube como streamer e uma transmissão ao vivo.

Dispara para cada novo inscrito do canal.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `user`, `userName` | O nome do inscrito. |
| `userId` | O ID do canal do inscrito. |
| `userType` | Sempre `youtube`. |
| `userProfileUrl` | A miniatura do inscrito. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

A cada dois minutos enquanto a transmissão está no ar, mas só quando uma ação usa este gatilho. Compara a lista de inscritos recentes com a da verificação anterior.

### Observações

- A primeira verificação só define a lista de comparação, então nada dispara para quem já estava inscrito.
- Só os 50 inscritos mais recentes são conferidos a cada vez.
- A YouTube Data API precisa de um login do streamer. A conta do bot não é usada aqui.

## User Timedout

- Classe: gatilho
- Código: 4031
- Tipo: YouTubeUserTimedout
- Categoria: YouTube/Channel & Statistics
- Requisitos: nada (ainda não implementado).

O Streamerz ainda não dispara isto.

### Campos

Nenhum.

### Argumentos

Nenhum.

### Quando

Nunca. O Streamerz ainda não o dispara.

### Observações

- O Streamerz ainda não dispara isto. Um castigo pode aparecer como User Banned, já que o chat só mostra que as mensagens do espectador foram removidas.
