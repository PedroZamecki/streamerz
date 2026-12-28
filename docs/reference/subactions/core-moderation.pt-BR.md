# Core / Moderation (subações)

Subações de moderação entre plataformas, que agem sobre identidades de espectadores vinculadas ou na plataforma ativa.

## Ban User

- Classe: subação
- Código: 99700
- Tipo: CrossPlatformBanUser
- Categoria: Core/Moderation
- Requisitos: uma pessoa vinculada em Moderação, ou conexões com as plataformas dos IDs vinculados

Bane uma pessoa vinculada na Twitch, na Kick e no YouTube.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pessoa | `person` | Nome da pessoa vinculada, ID do vínculo ou qualquer identificador ou ID vinculado de plataforma. Deixe vazio para resolver pelos argumentos do gatilho atual. |
| Twitch | `twitch` | Se o banimento também vale na Twitch quando vinculada (padrão: verdadeiro). |
| Kick | `kick` | Se o banimento também vale na Kick quando vinculada (padrão: verdadeiro). |
| YouTube | `youtube` | Se o banimento também vale no YouTube quando vinculada (padrão: verdadeiro). |
| Motivo | `reason` | Motivo de moderação opcional para Twitch e Kick. |

### Argumentos

- `linkedPersonFound`: verdadeiro se uma pessoa vinculada correspondente foi encontrada.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa encontrada.
- `moderationResult`: verdadeiro quando ao menos uma plataforma escolhida funcionou e nenhuma falhou.
- `succeededCount`, `failedCount`: quantas plataformas funcionaram e quantas falharam.
- `succeededPlatforms`, `failedPlatforms`: listas JSON com os nomes das plataformas.

## Timeout User

- Classe: subação
- Código: 99701
- Tipo: CrossPlatformTimeoutUser
- Categoria: Core/Moderation
- Requisitos: uma pessoa vinculada em Moderação, ou conexões com as plataformas dos IDs vinculados

Dá castigo (timeout) a uma pessoa vinculada na Twitch, na Kick e no YouTube pela duração configurada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pessoa | `person` | Nome da pessoa vinculada, ID do vínculo ou qualquer identificador ou ID vinculado de plataforma. Deixe vazio para resolver pelos argumentos do gatilho atual. |
| Duração | `duration` | Duração do castigo em segundos. Menos que 1 é enviado como 1. |
| Twitch | `twitch` | Se vale na Twitch quando vinculada (padrão: verdadeiro). |
| Kick | `kick` | Se vale na Kick quando vinculada (padrão: verdadeiro). |
| YouTube | `youtube` | Se vale no YouTube quando vinculada (padrão: verdadeiro). |
| Motivo | `reason` | Motivo de moderação opcional para Twitch e Kick. |

### Argumentos

- `linkedPersonFound`: verdadeiro se uma pessoa vinculada correspondente foi encontrada.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa encontrada.
- `moderationResult`: verdadeiro quando ao menos uma plataforma escolhida funcionou e nenhuma falhou.
- `succeededCount`, `failedCount`: quantas plataformas funcionaram e quantas falharam.
- `succeededPlatforms`, `failedPlatforms`: listas JSON com os nomes das plataformas.

## Unban User

- Classe: subação
- Código: 99702
- Tipo: CrossPlatformUnbanUser
- Categoria: Core/Moderation
- Requisitos: uma pessoa vinculada em Moderação e, para desbanir no YouTube, um ID de banimento do YouTube registrado

Remove banimentos ou castigos de uma pessoa vinculada na Twitch, na Kick e no YouTube.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pessoa | `person` | Nome da pessoa vinculada, ID do vínculo ou qualquer identificador ou ID vinculado de plataforma. Deixe vazio para resolver pelos argumentos do gatilho atual. |
| Twitch | `twitch` | Se desbane na Twitch quando vinculada (padrão: verdadeiro). |
| Kick | `kick` | Se desbane na Kick quando vinculada (padrão: verdadeiro). |
| YouTube | `youtube` | Se desbane no YouTube quando vinculada (padrão: verdadeiro). |

### Argumentos

- `linkedPersonFound`: verdadeiro se uma pessoa vinculada correspondente foi encontrada.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa encontrada.
- `moderationResult`: verdadeiro quando ao menos uma plataforma escolhida funcionou e nenhuma falhou.
- `succeededCount`, `failedCount`: quantas plataformas funcionaram e quantas falharam.
- `succeededPlatforms`, `failedPlatforms`: listas JSON com os nomes das plataformas.

## Lookup Linked Person

- Classe: subação
- Código: 99703
- Tipo: CrossPlatformLookupLinkedPerson
- Categoria: Core/Moderation

Procura um registro de pessoa vinculada por nome, ID do vínculo ou qualquer identidade de plataforma e coloca todos os IDs de plataforma vinculados nos argumentos da ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pessoa | `person` | Nome, ID do vínculo ou identificador ou ID de plataforma. Deixe vazio para resolver pelos argumentos do gatilho atual (`userId`, `uniqueId`, `userSlug`, `userName` ou `user`). |

### Argumentos

- `linkedPersonFound`: verdadeiro quando um registro vinculado correspondeu.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: definidos quando encontrado.

## Link Platform Identity

- Classe: subação
- Código: 99704
- Tipo: CrossPlatformLinkIdentity
- Categoria: Core/Moderation

Cria ou atualiza um registro de pessoa vinculada que liga identidades da Twitch, da Kick, do YouTube e do TikTok.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome da pessoa | `name` | Nome de exibição da pessoa vinculada. |
| ID de usuário na Twitch | `twitch` | ID numérico de usuário da Twitch. |
| ID de usuário na Kick | `kick` | ID numérico de usuário da Kick. |
| ID do canal no YouTube | `youtube` | ID do canal do YouTube. |
| Usuário no TikTok | `tiktok` | Identificador do TikTok (com ou sem `@`). |

### Argumentos

- `linkSuccess`: verdadeiro se o vínculo foi salvo.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: os valores salvos quando `linkSuccess` é verdadeiro.

## Unlink Platform Identity

- Classe: subação
- Código: 99705
- Tipo: CrossPlatformUnlinkIdentity
- Categoria: Core/Moderation

Remove uma identidade de plataforma de uma pessoa vinculada, ou apaga o registro inteiro quando All é escolhido.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Pessoa | `person` | Nome, ID do vínculo ou ID de plataforma da pessoa vinculada. |
| Plataforma | `platform` | Qual plataforma desvincular: `All` (0), `Twitch` (1), `Kick` (2), `YouTube` (3) ou `TikTok` (4). |

### Argumentos

- `unlinkSuccess`: verdadeiro se o registro foi atualizado ou removido.

## Delete Message

- Classe: subação
- Código: 99706
- Tipo: CrossPlatformDeleteMessage
- Categoria: Core/Moderation
- Requisitos: conexão com a plataforma de destino

Apaga uma mensagem de chat na Twitch, na Kick ou no YouTube, indicando a plataforma ou detectando-a pelo evento que disparou a ação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataforma | `platform` | `Auto` (0), `Twitch` (1), `Kick` (2) ou `YouTube` (3). `Auto` lê `eventSource`, `userType` ou `platform` dos argumentos do gatilho. |
| ID da mensagem | `messageId` | ID da mensagem de chat a apagar. Se ficar vazio, usa `msgId` ou `messageId` dos argumentos do gatilho. |

### Argumentos

- `deleteMessageResult`: verdadeiro quando a plataforma aceitou a exclusão.
