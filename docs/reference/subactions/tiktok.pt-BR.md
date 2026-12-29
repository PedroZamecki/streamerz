# TikTok (subações)

Subações para a live do TikTok.

## Get Stream Info

- Classe: subação
- Código: 43003
- Tipo: TikTokGetStreamInfo
- Categoria: TikTok
- Requisitos: nada a configurar. Os valores vêm da live do TikTok a que o Streamerz está conectado.

Lê o que o Streamerz sabe sobre a live do TikTok e acrescenta aos argumentos: se a live está no ar, o ID da sala, a contagem de espectadores e o total de curtidas e moedas. Não inicia uma conexão com o TikTok.

### Campos

Nenhum.

### Argumentos

- `isLive`: verdadeiro enquanto o Streamerz está conectado à live do TikTok.
- `isPaused`: verdadeiro enquanto conectado e o TikTok informa que a LIVE está pausada. A pausa mantém o chat conectado.
- `roomId`: o ID da sala da live.
- `viewerCount`: a última contagem de espectadores informada pela live.
- `totalLikes`: as curtidas contadas nesta live.
- `totalCoins`: as moedas contadas nesta live.

### Observações

- Sem conexão com o TikTok, `roomId` é vazio e as contagens são zero.
- Os valores ficam como estavam quando a conexão fechou. Eles zeram quando outra live começa.

## Set Stream Title

- Classe: subação
- Código: 43010
- Tipo: TikTokSetStreamTitle
- Categoria: TikTok
- Requisitos: envio do TikTok configurado (extensão do navegador conectada) para atualizar uma sala ao vivo; fora do ar, salva o título localmente para a próxima live

Define o título da LIVE do TikTok. Fora do ar, o Streamerz salva o título (`tiktok.nextTitle`) e o aplica na próxima live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O novo título da live. |

### Argumentos

- `titleSuccess`: verdadeiro quando o título foi atualizado na LIVE do TikTok ou salvo para a próxima, falso caso contrário.
- `titleSavedForNextLive`: verdadeiro quando o TikTok estava fora do ar e o título foi salvo para a próxima live.
