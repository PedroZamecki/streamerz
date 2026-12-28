# Twitch / Subscribers (subações)

A contagem de inscritos do seu canal da Twitch. As duas precisam do login do dono do canal.

## Get Subscriber Count

- Classe: subação
- Código: 508
- Tipo: Get Subscriber Count
- Categoria: Twitch/Subscribers
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lê o número total de inscritos do canal.

### Campos

Nenhum.

### Argumentos

Acrescenta `totalSubscribers`, o número total de inscritos.

## Get Latest Subscriber

- Classe: subação
- Código: 509
- Tipo: Get Latest Subscriber
- Categoria: Twitch/Subscribers
- Requisitos: um login na Twitch como dono do canal (o streamer)

Faz a mesma chamada de Get Subscriber Count.

### Campos

Nenhum.

### Argumentos

- `totalSubscribers`: o número total de inscritos.
- `latestSubscriber.userName`, `latestSubscriber.userLogin`, `latestSubscriber.userId`: quem se inscreveu por último (nome de exibição, login, ID).
- `latestSubscriber.tier` (`Tier1`, `Tier2`, `Tier3` ou `Prime`) e `latestSubscriber.isGift`.

### Observações

- A Twitch não tem uma chamada para o último inscrito, então é o último que o Streamerz viu (um Sub, Resub ou Gift Sub, quem o recebeu), mantido entre reinícios. Antes do primeiro, só o total é definido.

## Is Subscribed

- Classe: subação
- Código: 99513
- Tipo: TwitchIsSubscribed
- Categoria: Twitch/Subscribers
- Requisitos: um login na Twitch como dono do canal (o streamer)

Diz se alguém é inscrito no canal e em qual nível. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

- `isSubscribed`: verdadeiro quando é inscrito.
- `subscriptionTier`: 1, 2 ou 3 (0: não inscrito).
- `isGift`, `gifterUser`: se foi um presente e de quem.
