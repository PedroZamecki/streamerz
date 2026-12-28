# Core / Moderation (gatilhos)

Gatilhos para eventos de moderação de identidades vinculadas entre plataformas.

## Moderation Applied

- Classe: gatilho
- Código: 99700
- Tipo: CrossPlatformModerationApplied
- Categoria: Core/Moderation

Dispara sempre que a moderação entre plataformas roda para uma pessoa vinculada, pela página Moderação ou pelas subações Cross-Platform Ban, Timeout ou Unban.

### Campos

Nenhum.

### Argumentos

- `operation`: `ban`, `timeout` ou `unban`.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa vinculada.
- `duration`: duração do castigo em segundos (`0` para banir ou desbanir).
- `reason`: o motivo da moderação.
- `succeededCount`, `failedCount`: quantas plataformas funcionaram ou falharam.
- `succeededPlatforms`, `failedPlatforms`: listas com os nomes das plataformas.

### Quando

Quando a moderação entre plataformas termina de rodar nas plataformas escolhidas.

## Linked User Banned

- Classe: gatilho
- Código: 99701
- Tipo: CrossPlatformLinkedUserBanned
- Categoria: Core/Moderation

Dispara quando um usuário de um registro de pessoa vinculada é banido na Twitch, na Kick ou no YouTube.

### Campos

Nenhum.

### Argumentos

Todos os argumentos do evento de banimento da plataforma de origem, além de:

- `sourcePlatform`: `twitch`, `kick` ou `youtube`.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa vinculada encontrada.

### Quando

Quando um evento de banimento que chega de uma plataforma corresponde a um registro de pessoa vinculada.

## Linked User Timed Out

- Classe: gatilho
- Código: 99702
- Tipo: CrossPlatformLinkedUserTimedOut
- Categoria: Core/Moderation

Dispara quando um usuário de um registro de pessoa vinculada recebe castigo na Twitch ou na Kick.

### Campos

Nenhum.

### Argumentos

Todos os argumentos do evento de castigo da plataforma de origem, além de:

- `sourcePlatform`: `twitch` ou `kick`.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa vinculada encontrada.

### Quando

Quando um evento de castigo que chega de uma plataforma corresponde a um registro de pessoa vinculada.

## Linked User Unbanned

- Classe: gatilho
- Código: 99703
- Tipo: CrossPlatformLinkedUserUnbanned
- Categoria: Core/Moderation

Dispara quando um usuário de um registro de pessoa vinculada é desbanido ou tem o castigo removido na Twitch.

### Campos

Nenhum.

### Argumentos

Todos os argumentos do evento de desbanimento da Twitch (ou do chat compartilhado) de origem, além de:

- `sourcePlatform`: `twitch`.
- `linkedPersonId`, `linkedPersonName`, `linkedTwitchId`, `linkedKickId`, `linkedYouTubeId`, `linkedTikTokId`: dados da pessoa vinculada encontrada.

### Quando

Quando um evento de desbanimento que chega corresponde a um registro de pessoa vinculada.
