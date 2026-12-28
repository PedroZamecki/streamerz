# YouTube / Moderation (subações)

Subações que banem ou dão castigo a um usuário no chat ao vivo do YouTube.

## Ban User

- Classe: subação
- Código: 4008
- Tipo: YouTubeBanUser
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Bane um usuário do chat ao vivo da live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| ID do usuário | `userId` | O ID do canal do YouTube do usuário a banir. |

### Argumentos

- `banResult`: verdadeiro quando o YouTube aceitou o banimento.
- `banId`: o ID do recurso de banimento devolvido pelo YouTube (use com Unban User).
- `bannedUser`, `bannedUserName` e `bannedUserId`: o ID de usuário como informado.
- `bannedUserType`: `youtube`.

### Observações

- Sempre usa o login do streamer, nunca o do bot.
- O Streamerz não consulta nomes do YouTube, então os argumentos de nome também trazem o ID.

## Timeout User

- Classe: subação
- Código: 4009
- Tipo: YoUTubeTimeoutUser
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Dá castigo (timeout) a um usuário no chat ao vivo da live, por um número de segundos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live que o Streamerz está lendo. |
| ID do usuário | `userId` | O ID do canal do YouTube do usuário. |
| Duração (segundos) | `duration` | Quanto tempo o castigo dura, em segundos. |

### Argumentos

- `timeoutResult`: verdadeiro quando o YouTube aceitou o castigo.
- `banId`: o ID do recurso de banimento devolvido pelo YouTube.
- `bannedUser`, `bannedUserName` e `bannedUserId`: o ID de usuário como informado.
- `bannedUserType`: `youtube`.

### Observações

- Sempre usa o login do streamer, nunca o do bot.
- O Streamerz não consulta nomes do YouTube, então os argumentos de nome também trazem o ID.

## Unban User

- Classe: subação
- Código: 4015
- Tipo: YouTubeUnbanUser
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Remove um banimento ativo do chat ao vivo do YouTube pelo ID do banimento, ou o único banimento registrado para o canal do usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do banimento | `banId` | O ID do recurso de banimento do YouTube devolvido por Ban User ou Timeout User. |
| ID do usuário | `userId` | ID opcional do canal do YouTube, usado para achar o único banimento registrado quando o ID do banimento está vazio. |

### Argumentos

- `unbanResult`: verdadeiro quando o YouTube removeu o banimento.
- `banId`: o ID do banimento removido.

## Delete Message

- Classe: subação
- Código: 4016
- Tipo: YouTubeDeleteMessage
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Apaga uma mensagem do chat ao vivo do YouTube pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `messageId` | O ID da mensagem do chat ao vivo a apagar. |

### Argumentos

- `deleteMessageResult`: verdadeiro quando o YouTube apagou a mensagem.

## Add Moderator

- Classe: subação
- Código: 4017
- Tipo: YouTubeAddModerator
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Adiciona um usuário como moderador do chat ao vivo do YouTube.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live ativa. |
| ID do canal do usuário | `userId` | O ID do canal do YouTube do usuário a promover. |

### Argumentos

- `addModeratorResult`: verdadeiro quando o YouTube adicionou o moderador.
- `moderatorId`: o ID do recurso de moderador do YouTube.

## Remove Moderator

- Classe: subação
- Código: 4018
- Tipo: YouTubeRemoveModerator
- Categoria: YouTube/Moderation
- Requisitos: um login no YouTube (o streamer)

Remove um moderador do chat ao vivo do YouTube.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Transmissão | `broadcast` | O ID de vídeo da live. Deixe vazio para a live ativa. |
| ID do moderador | `moderatorId` | ID do recurso de moderador do YouTube (opcional se o ID do canal do usuário for informado). |
| ID do canal do usuário | `userId` | ID do canal do YouTube usado para achar o ID do moderador quando o ID do moderador está vazio. |

### Argumentos

- `removeModeratorResult`: verdadeiro quando o YouTube removeu o moderador.
