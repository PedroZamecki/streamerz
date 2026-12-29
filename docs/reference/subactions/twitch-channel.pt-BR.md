# Twitch / Channel (subações)

A live em si na Twitch: título, jogo, marcadores, clipes, contagem de espectadores e conteúdo de marca.

## Set Channel Title

- Classe: subação
- Código: 15
- Tipo: SetChannelTitle
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Muda o título da live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O novo título. Variáveis como `%user%` são preenchidas primeiro. |

### Argumentos

- `titleSuccess`: verdadeiro quando a Twitch aceitou o novo título, senão falso.

## Set Channel Game

- Classe: subação
- Código: 16
- Tipo: SetChannelGame
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Muda o jogo ou a categoria da live. O Streamerz procura o jogo na Twitch primeiro e depois o define.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fonte | `source` | Nome do jogo (0): o campo Jogo é procurado pelo nome. ID do jogo (1): o campo ID do jogo é usado como está. |
| Jogo | `game` | O nome do jogo. |
| ID do jogo | `gameId` | O ID do jogo na Twitch. |

### Argumentos

- `gameSuccess`: verdadeiro quando a Twitch aceitou o novo jogo, senão falso.
- `gameId`, `gameName`: o jogo que a Twitch encontrou.
- `gameBoxArt`: a URL da capa do jogo, em 285x380.

### Observações

- O jogo é procurado por `gameId` quando Origem é ID do jogo e `gameId` está preenchido. Senão, é procurado por `game`, o nome.
- Quando a Twitch não acha o jogo, `gameSuccess` fica falso.

## Create Stream Marker

- Classe: subação
- Código: 17
- Tipo: CreateStreamMarker
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Adiciona um marcador no ponto atual da live, para achar depois.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Descrição | `description` | O texto do marcador. |

### Argumentos

- `streamMarkerSuccess`: verdadeiro quando a Twitch criou o marcador, senão falso.
- `streamMarkerId`, `streamMarkerCreatedAt`, `streamMarkerDescription`, `streamMarkerPosition`: o que a Twitch devolveu sobre o marcador. A posição é em segundos desde o começo da live.

## Create Clip

- Classe: subação
- Código: 18
- Tipo: CreateClip
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Cria um clipe da live e acrescenta o link dele aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O título do clipe. Vazio: o título da live. |
| Duração | `duration` | A duração do clipe, de 5 a 60 segundos. Vazio: 30 segundos. |
| Permitir clipe com atraso | `hasDelay` | Deixa a Twitch incluir um atraso ao criar o clipe. Desligado quando omitido. |

### Argumentos

- `createClipSuccess`: verdadeiro quando a Twitch criou o clipe, senão falso.
- `clipId`, `createClipId`: o ID do clipe.
- `createClipUrl`: o link do clipe.
- `createClipEditUrl`: o link para editar e publicar o clipe, válido por 24 horas.
- `createClipCreatedAt`: quando o Streamerz criou o clipe, como data e hora ISO.

### Observações

- A Twitch cria o clipe com os últimos segundos da live, e só enquanto ela está no ar.

## Add Viewer Count

- Classe: subação
- Código: 24
- Tipo: TwitchAddViewerCount
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Lê quantos espectadores a live tem agora.

### Campos

Nenhum.

### Argumentos

- `viewerCount`: o número de espectadores. É 0 quando a live está fora do ar.

## Set Channel Branded Content

- Classe: subação
- Código: 564
- Tipo: SetChannelBrandedContent
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Liga ou desliga a marcação de conteúdo de marca do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conteúdo de marca | `status` | Ligado liga a marcação, desligado a desliga. |

### Argumentos

- `success`: verdadeiro quando a Twitch aceitou a mudança, senão falso.

## Get Stream Info

- Classe: subação
- Código: 99515
- Tipo: TwitchGetStreamInfo
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Diz se um canal da Twitch está ao vivo, com título, jogo, espectadores e tempo no ar. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | O canal. Vazio: o seu. |

### Argumentos

- `isLive`: verdadeiro enquanto a live está no ar.
- `streamTitle`, `streamCategory`: o título e a categoria.
- `viewerCount`: quantos estão assistindo.
- `startedAt`, `uptime`, `uptimeSeconds`: quando começou e há quanto tempo está no ar (`1:02:03`).
- `streamPlatform`: a plataforma (`twitch`, `kick`).
- `gameId`, `language`, `thumbnailUrl`: o restante que a Twitch informa.

## Get Hype Train

- Classe: subação
- Código: 99516
- Tipo: TwitchGetHypeTrain
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lê o hype train do canal e o recorde dele. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

- `hypeTrainActive`: verdadeiro enquanto um está rodando.
- `hypeTrainLevel`, `hypeTrainProgress`, `hypeTrainGoal`, `hypeTrainTotal`: em que ponto está.
- `hypeTrainStartedAt`, `hypeTrainEndsAt`: quando começou e quando termina.
- `hypeTrainRecordLevel`, `hypeTrainRecordTotal`: o melhor do canal.

## Get Creator Goals

- Classe: subação
- Código: 99517
- Tipo: TwitchGetCreatorGoals
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lista as metas do canal (seguidores, inscrições, bits). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

- `goalCount`: quantas metas foram encontradas.
- `goal0Type`, `goal0Description`, `goal0Current`, `goal0Target` e assim por diante para cada uma (`goal1Type`...).

## Get Bits Leaderboard

- Classe: subação
- Código: 99518
- Tipo: TwitchGetBitsLeaderboard
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lista quem mais mandou bits. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Período | `period` | Todo o período, hoje, esta semana, este mês ou este ano. |
| Quantos | `count` | Quantos, de 1 a 100. |

### Argumentos

- `bitsLeaderCount`: quantas pessoas foram encontradas.
- `bitsLeader0User`, `bitsLeader0UserName`, `bitsLeader0UserId`, `bitsLeader0Bits`, `bitsLeader0Rank` e assim por diante para cada uma (`bitsLeader1User`...).

## Set Content Classification

- Classe: subação
- Código: 99519
- Tipo: TwitchSetContentClassification
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Define os rótulos de classificação de conteúdo da live: os marcados ligados, os outros desligados. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Classificações | `labels` | Os rótulos que valem para a live. A Twitch define sozinha o de jogo para maiores, pela categoria. |

### Argumentos

Nenhum valor definido.

## Set Stream Language

- Classe: subação
- Código: 99520
- Tipo: TwitchSetStreamLanguage
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Define o idioma da live. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| language | `language` | Um código de duas letras como `en` ou `pt`, ou `other`. |

### Argumentos

Nenhum valor definido.

## Set Stream Delay

- Classe: subação
- Código: 99521
- Tipo: TwitchSetStreamDelay
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch como dono do canal (o streamer)

Define o atraso da live (só para parceiros). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Atraso | `delay` | Quanto, até 15 minutos. 0: nenhum. |

### Argumentos

Nenhum valor definido.

## Get Shared Chat

- Classe: subação
- Código: 99541
- Tipo: TwitchGetSharedChat
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Diz se o canal está em um Shared Chat e com quais canais. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

Nenhum.

### Argumentos

- `sharedChatActive`: verdadeiro enquanto está em um.
- `sharedChatSessionId`, `sharedChatHostId`: a sessão e quem a iniciou.
- `sharedChatParticipantCount`, `sharedChatParticipant0Id`...: os canais que estão nela.

## Get Channel Info

- Classe: subação
- Código: 99542
- Tipo: TwitchGetChannelInfo
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Lê o título, o jogo, o idioma e as tags de um canal: o seu ou o de qualquer um. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | O canal. Vazio: o seu. |

### Argumentos

- `channelUser`, `channelUserName`, `channelUserId`: o canal.
- `channelTitle`, `channelGame`, `channelGameId`, `channelLanguage`, `channelTags` (separadas por vírgulas).

## Get Latest Video

- Classe: subação
- Código: 99543
- Tipo: TwitchGetLatestVideo
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch

Encontra o último vídeo de um canal: a última live, envio ou destaque. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | O canal. Vazio: o seu. |
| kind | `kind` | A última live (uma transmissão passada), o último envio ou o último destaque. |

### Argumentos

- `videoFound`: verdadeiro quando há um.
- `videoId`, `videoTitle`, `videoUrl`, `videoDuration` (como a Twitch escreve, `1h2m3s`), `videoCreatedAt`, `videoViews`, `videoThumbnail`.

## Create Clip From VOD

- Classe: subação
- Código: 99545
- Tipo: TwitchCreateClipFromVod
- Categoria: Twitch/Channel
- Requisitos: um login na Twitch com a permissão de clipes (Contas, Mais permissões)

Cria um clipe de uma live passada ou de um momento anterior desta. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Vídeo | `videoId` | O ID ou o link do vídeo. Vazio: a última live (esta, enquanto ao vivo). |
| Termina em | `offset` | Onde o clipe termina, contando do começo do vídeo. Vazio: o fim dele. |
| Duração | `duration` | A duração do clipe, de 5 a 60 segundos. Vazio: 30 segundos. |
| Título | `title` | O título do clipe. Vazio: o título do vídeo. |

### Argumentos

- `createClipSuccess`: verdadeiro quando a Twitch criou o clipe, senão falso.
- `clipId`, `createClipId`: o ID do clipe.
- `createClipUrl`: o link do clipe.
- `createClipEditUrl`: o link para editar e publicar o clipe, válido por 24 horas.
- `createClipCreatedAt`: quando o Streamerz criou o clipe, como data e hora ISO.
