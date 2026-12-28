# Kick / Subscriptions (gatilhos)

Gatilhos para as inscrições da Kick: uma inscrição nova, uma presenteada ou várias presenteadas de uma vez.

## Subscription

- Classe: gatilho
- Código: 35014
- Tipo: KickSubscription
- Categoria: Kick/Subscriptions
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando alguém se inscreve na Kick.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: o inscrito.
- `months`, `monthsSubscribed`: o número de meses (1 quando a Kick não informa).
- `duration`: `1`.
- `subscribedAt`: quando o Streamerz viu o evento.
- `expiresAt`: vazio.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa uma inscrição de um mês. Renovações por mais de um mês disparam Resubscription.

## Gift Subscription

- Classe: gatilho
- Código: 35016
- Tipo: KickGiftSubscription
- Categoria: Kick/Subscriptions
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando alguém presenteia uma inscrição a um usuário na Kick.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem presenteou. O nome é `Anonymous` quando a Kick não informa um.
- `count`: `1`.
- `totalGifted`: quantas inscrições quem presenteou já deu no total.
- `subscribedAt`: quando o Streamerz viu o evento.
- `recipient.userName`: o nome de quem recebeu.
- `recipient.userLogin`: o nome de quem recebeu em minúsculas.
- `recipient.platform`: `kick`.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa uma inscrição presenteada com um destinatário.

### Observações

- Quando a Kick informa um presente sem o nome de quem recebeu, este gatilho ainda dispara, com `recipient.userName` vazio.

## Mass Gift Subscription

- Classe: gatilho
- Código: 35017
- Tipo: KickMassGiftSubscription
- Categoria: Kick/Subscriptions
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando alguém presenteia inscrições a vários usuários de uma vez na Kick.

### Campos

Nenhum.

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem presenteou. O nome é `Anonymous` quando a Kick não informa um.
- `count`: quantos destinatários.
- `totalGifted`: quantas inscrições quem presenteou já deu no total.
- `subscribedAt`: quando o Streamerz viu o evento.
- `recipient.0.userName`, `recipient.0.userLogin`, `recipient.0.platform`: o primeiro destinatário. Os próximos usam `recipient.1.`, `recipient.2.` e assim por diante.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.

### Quando

Quando a Kick informa um presente com dois ou mais destinatários.
