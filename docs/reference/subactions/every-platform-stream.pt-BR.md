# Every Platform / Stream (subações)

A live em cada plataforma escolhida, ou na de onde veio o gatilho.

## Set Stream Title

- Classe: subação
- Código: 99729
- Tipo: AllSetStreamTitle
- Categoria: Every Platform/Stream
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Define o título da live em cada plataforma escolhida. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Título | `title` | O título. As variáveis são preenchidas primeiro. |

### Argumentos

- Os do Set Title de cada plataforma.

## Set Category

- Classe: subação
- Código: 99730
- Tipo: AllSetCategory
- Categoria: Every Platform/Stream
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Define a categoria em cada plataforma escolhida (Twitch, Kick). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Categoria | `category` | A categoria, pelo nome (vale a melhor correspondência da plataforma). |

### Argumentos

- Os do Set Category de cada plataforma.

## Get Stream Info

- Classe: subação
- Código: 99731
- Tipo: AllGetStreamInfo
- Categoria: Every Platform/Stream
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Diz se a live está no ar em cada plataforma escolhida, com os espectadores e o tempo no ar. Com várias, os valores de cada uma também vêm com o nome dela na frente, e os espectadores são somados. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |

### Argumentos

- `isLive`: verdadeiro enquanto a live está no ar.
- `streamTitle`, `streamCategory`: o título e a categoria.
- `viewerCount`: quantos estão assistindo.
- `startedAt`, `uptime`, `uptimeSeconds`: quando começou e há quanto tempo está no ar (`1:02:03`).
- `streamPlatform`: a plataforma (`twitch`, `kick`).
- `twitchIsLive`, `kickViewerCount`, `tiktokUptime`... : os de cada plataforma, quando várias são escolhidas.

## Update Stream

- Classe: subação
- Código: 99734
- Tipo: AllUpdateStream
- Categoria: Every Platform/Stream
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Define o título, a categoria e as tags da live em cada plataforma escolhida, em uma etapa. Só o que está preenchido muda. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Título (vazio: como está) | `title` | O novo título. |
| Categoria (vazio: como está) | `category` | A nova categoria, pelo nome (Twitch e Kick). |
| Tags, uma por linha (vazio: como estão) | `tags` | As novas tags (Twitch, Kick e YouTube). |

### Argumentos

- Os do Set Title, do Set Category e do Set Tags de cada plataforma.

### Observações

- Uma plataforma sem categoria ou tags (a categoria do YouTube é definida à parte, o TikTok não tem tags) só pula essa parte.

