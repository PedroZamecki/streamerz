# Kick / Channel (subações)

Muda o título e a categoria do canal da Kick.

## Set Channel Title

- Classe: subação
- Código: 35030
- Tipo: KickSetChannelTitle
- Categoria: Kick/Channel
- Requisitos: um login de streamer na Kick

Define o título da live na Kick. As variáveis são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O novo título. |

### Argumentos

- `titleSuccess`: verdadeiro quando a Kick aceitou o novo título.

### Observações

- A mudança é feita com a conta do streamer. A conta do bot nunca é usada aqui.

## Set Channel Category

- Classe: subação
- Código: 35031
- Tipo: KickSetChannelCategory
- Categoria: Kick/Channel
- Requisitos: um login de streamer na Kick

Define a categoria da live na Kick. A categoria é encontrada pelo ID quando ele é informado, senão pelo nome. No caso do nome, a correspondência exata vence; senão, usa o primeiro resultado da busca.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Fonte | `source` | Um número inteiro. |
| Nome da categoria | `categoryName` | O nome da categoria. |
| ID da categoria | `categoryId` | O ID da categoria, um número. |

### Argumentos

- `category.success`: verdadeiro quando a categoria foi definida.
- `category.id`, `category.name` e `category.thumbnail`: a categoria encontrada, definidos quando uma é encontrada.

### Observações

- `source` é salvo, mas ainda não é lido.
- A mudança é feita com a conta do streamer. A conta do bot nunca é usada aqui.

## Set Channel Tags

- Classe: subação
- Código: 35032
- Tipo: KickSetChannelTags
- Categoria: Kick/Channel
- Requisitos: um login de streamer na Kick

Define as tags personalizadas da live na Kick. Substitui as tags atuais pela lista informada (até 10).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tags | `tags` | Uma lista de nomes de tags a definir no canal. |

### Argumentos

- `tagsSuccess`: verdadeiro quando a Kick aceitou a nova lista, falso caso contrário.

### Observações

- A Kick limita as tags personalizadas a 10 por canal.

## Add Channel Tag

- Classe: subação
- Código: 35033
- Tipo: KickAddChannelTag
- Categoria: Kick/Channel
- Requisitos: um login de streamer na Kick

Acrescenta uma tag à lista de tags personalizadas do canal sem apagar as outras.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tag | `tag` | O nome da tag a acrescentar. |

### Argumentos

- `tagSuccess`: verdadeiro quando a tag foi acrescentada ou já existia, falso em caso de falha.

### Observações

- Se a tag já existe, ela não é duplicada.

## Clear Channel Tags

- Classe: subação
- Código: 35034
- Tipo: KickClearChannelTags
- Categoria: Kick/Channel
- Requisitos: um login de streamer na Kick

Apaga todas as tags personalizadas do canal da Kick.

### Campos

Nenhum.

### Argumentos

- `tagsSuccess`: verdadeiro quando as tags foram apagadas, falso caso contrário.

## Get KICKs Leaderboard

- Classe: subação
- Código: 99605
- Tipo: KickGetKicksLeaderboard
- Categoria: Kick/Channel
- Requisitos: o login do streamer na Kick

Lista quem mais presenteou KICKs. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Período | `period` | Todo o período, este mês ou esta semana. |
| Quantos | `count` | Quantos, de 1 a 100. |

### Argumentos

- `kicksLeaderCount`: quantas pessoas foram encontradas.
- `kicksLeader0User`, `kicksLeader0UserName`, `kicksLeader0UserId`, `kicksLeader0Kicks`, `kicksLeader0Rank` e assim por diante para cada uma (`kicksLeader1User`...).

## Get Stream Info

- Classe: subação
- Código: 99606
- Tipo: KickGetStreamInfo
- Categoria: Kick/Channel
- Requisitos: o login do streamer na Kick

Diz se a live da Kick está no ar, com título, categoria, espectadores e tempo no ar. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

- `isLive`: verdadeiro enquanto a live está no ar.
- `streamTitle`, `streamCategory`: o título e a categoria.
- `viewerCount`: quantos estão assistindo.
- `startedAt`, `uptime`, `uptimeSeconds`: quando começou e há quanto tempo está no ar (`1:02:03`).
- `streamPlatform`: a plataforma (`twitch`, `kick`).
- `language`, `thumbnailUrl`: o restante que a Kick informa.

## Remove Channel Tag

- Classe: subação
- Código: 99607
- Tipo: KickRemoveChannelTag
- Categoria: Kick/Channel
- Requisitos: o login do streamer na Kick

Remove uma tag do canal da Kick. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tag | `tag` | A tag. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.
