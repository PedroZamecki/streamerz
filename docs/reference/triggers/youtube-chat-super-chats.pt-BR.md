# YouTube / Chat & Super Chats (gatilhos)

Mensagens no chat ao vivo do YouTube, e as mensagens pagas, figurinhas e presentes enviados nele.

## Message

- Classe: gatilho
- Código: 4003
- Tipo: YouTubeMessage
- Categoria: YouTube/Chat & Super Chats
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara em toda mensagem do chat ao vivo do YouTube.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `message` | O texto da mensagem. Os emotes aparecem no texto como os nomes deles. |
| `parts` | A mensagem como uma lista de partes de texto e emoji, em JSON. |
| `emotes` | Os emotes do YouTube na mensagem, em JSON (nome, posição, imagem). |
| `rawInput`, `input0`... | As palavras da mensagem, do mesmo jeito que os comandos de chat as separam. |
| `user`, `userName`, `userId`, `userType`, `userProfileUrl` | O autor. `user` vem sem `@`. |
| `color`, `badges` | A cor do nome e os emblemas do autor. |
| `isSubscribed`, `isSponsor`, `userIsSponsor` | Ligado quando o autor é membro do canal. |
| `isModerator`, `isOwner`, `isVerified` | O papel do autor no chat. |
| `messageId`, `id` | O ID da mensagem. |
| `publishedAt` | Quando a mensagem foi enviada, se o YouTube informou a hora. |
| `broadcastUsername`, `broadcastUserId` | O nome e o ID do canal, quando definidos. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Para cada mensagem do chat que o Streamerz lê do chat ao vivo.

### Observações

- Para a primeira mensagem de um usuário, o Streamerz também dispara First Words, logo antes deste gatilho.

## Message Deleted

- Classe: gatilho
- Código: 4004
- Tipo: YouTubeMessageDeleted
- Categoria: YouTube/Chat & Super Chats
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando uma mensagem é removida do chat ao vivo do YouTube.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `messageId` | O ID da mensagem removida. |
| `broadcastId`, `broadcast.*` | A transmissão ao vivo, como Broadcast Started a define. |

### Quando

Quando a página do chat informa que uma mensagem foi removida. Dispara pela remoção da mensagem, não importa quem a removeu.

### Observações

- Só com este evento o Streamerz não sabe o autor de uma mensagem removida, apenas o ID dela.

## Super Chat

- Classe: gatilho
- Código: 4006
- Tipo: YouTubeSuperChat
- Categoria: YouTube/Chat & Super Chats
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando chega um Super Chat no YouTube.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `amount` | O valor como o YouTube mostra, por exemplo `$5.00`. |
| `microAmount` | O valor em milionésimos da moeda. |
| `currencyCode` | O código da moeda, por exemplo `USD`. |
| `tier` | A cor de fundo do Super Chat, do YouTube. |
| `message` | O texto do Super Chat. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Para cada Super Chat que o Streamerz lê no chat.

### Observações

- O valor e a moeda vêm do texto que o YouTube mostra, então um formato incomum pode ser lido errado.

## Super Sticker

- Classe: gatilho
- Código: 4007
- Tipo: YouTubeSuperSticker
- Categoria: YouTube/Chat & Super Chats
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando chega uma Super Sticker no YouTube.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `amount`, `microAmount`, `currencyCode` | O valor, como em Super Chat. |
| `tier` | A cor de fundo da figurinha, do YouTube. |
| `stickerAltText` | O rótulo da figurinha. |
| `stickerImageUrl` | A imagem da figurinha. |
| `stickerLanguage` | Sempre `en`. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Para cada Super Sticker que o Streamerz lê no chat.

## Jewels Gifted

- Classe: gatilho
- Código: 4030
- Tipo: YouTubeJewelsGifted
- Categoria: YouTube/Chat & Super Chats
- Requisitos: um canal ou vídeo do YouTube definido e uma transmissão ao vivo (sem login).

Dispara quando um espectador presenteia joias no chat do YouTube.

### Campos

Nenhum.

### Argumentos

| Argumento | Conteúdo |
| --- | --- |
| `jewelCount` | O número de joias. |
| `gift.jewelsAmount` | O mesmo número. |
| Os argumentos do autor | `user`, `userName`, `userId` e os outros que as mensagens do chat têm. |

### Quando

Para cada presente de joias que o Streamerz lê no chat.
