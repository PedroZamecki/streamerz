# YouTube / Broadcast (subações)

A transmissão em si: tags, categoria, privacidade e fim, e o que ela informa sobre si mesma.

## Set Tags

- Classe: subação
- Código: 99654
- Tipo: YouTubeSetTags
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Define as tags da transmissão. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Tags (uma por linha) | `tags` | As tags, uma por linha. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Add Tag

- Classe: subação
- Código: 99655
- Tipo: YouTubeAddTag
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Adiciona uma tag à transmissão. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Tag | `tag` | A tag. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Remove Tag

- Classe: subação
- Código: 99656
- Tipo: YouTubeRemoveTag
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Remove uma tag da transmissão. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Tag | `tag` | A tag. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Clear Tags

- Classe: subação
- Código: 99657
- Tipo: YouTubeClearTags
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Remove todas as tags da transmissão. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |

### Argumentos

Nenhum valor definido.

## Set Category

- Classe: subação
- Código: 99658
- Tipo: YouTubeSetCategory
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Define a categoria da transmissão (Gaming, Music...). Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Categoria | `category` | Uma das categorias do YouTube. |

### Argumentos

Nenhum valor definido.

## Set Privacy

- Classe: subação
- Código: 99659
- Tipo: YouTubeSetPrivacy
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Define quem pode assistir: todos, quem tem o link ou só você. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Quem pode assistir | `privacy` | Pública, não listada ou privada. |

### Argumentos

Nenhum valor definido.

## End Stream

- Classe: subação
- Código: 99660
- Tipo: YouTubeEndStream
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Encerra a transmissão do YouTube. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |

### Argumentos

Nenhum valor definido.

### Observações

- O modo de desenvolvimento a mantém em vez de encerrar a live.

## Get Broadcast Info

- Classe: subação
- Código: 99661
- Tipo: YouTubeGetBroadcastInfo
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Diz se a transmissão do YouTube está no ar, com título, categoria, espectadores, curtidas e tempo no ar. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |

### Argumentos

- `isLive`: verdadeiro enquanto a live está no ar.
- `streamTitle`, `streamCategory`: o título e a categoria.
- `viewerCount`: quantos estão assistindo.
- `startedAt`, `uptime`, `uptimeSeconds`: quando começou e há quanto tempo está no ar (`1:02:03`).
- `streamPlatform`: a plataforma (`twitch`, `kick`).
- `broadcastId`, `likeCount`, `viewCount`, `scheduledStart`: o restante que o YouTube informa.

## Go Live

- Classe: subação
- Código: 99664
- Tipo: YouTubeGoLive
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Leva a transmissão do YouTube para teste (a prévia) ou ao ar. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Mover para | `stage` | Teste ou Ao vivo. |

### Argumentos

Nenhum valor definido.

### Observações

- O sinal já precisa estar chegando, como o YouTube exige. O modo de desenvolvimento o mantém em vez de ir ao ar.

## Add to Playlist

- Classe: subação
- Código: 99666
- Tipo: YouTubeAddToPlaylist
- Categoria: YouTube/Broadcast
- Requisitos: o login do streamer no YouTube (dono ou moderador do chat)

Adiciona o vídeo da transmissão ao fim de uma playlist do canal. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | Qual transmissão: vazio para a que está no ar, ou o ID de um vídeo. |
| Playlist (o id ou o link) | `playlist` | O ID da playlist (`PL...`), ou um link para ela. |

### Argumentos

- `playlistItemId`: o lugar do vídeo na playlist, com o nome que o YouTube dá.

