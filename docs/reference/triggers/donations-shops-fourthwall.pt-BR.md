# Donations & Shops / Fourthwall (gatilhos)

Gatilhos para eventos da Fourthwall: produtos, pedidos, presentes, doações, assinaturas, bilhetes de agradecimento, inscrições no boletim e sorteios de presentes.

## Fourthwall Product Created

- Classe: gatilho
- Código: 24001
- Tipo: FourthwallProductCreated
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando a Fourthwall informa um produto novo.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `product:created` ou `ProductCreated`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Product Updated

- Classe: gatilho
- Código: 24002
- Tipo: FourthwallProductUpdated
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando a Fourthwall informa um produto alterado.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `product:updated` ou `ProductUpdated`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Gift Purchase

- Classe: gatilho
- Código: 24003
- Tipo: FourthwallGiftPurchase
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando alguém compra um presente na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `gift:purchase` ou `GiftPurchase`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Order Placed

- Classe: gatilho
- Código: 24004
- Tipo: FourthwallOrderPlaced
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando um novo pedido é feito na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `order:placed` ou `OrderPlaced`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Order Updated

- Classe: gatilho
- Código: 24005
- Tipo: FourthwallOrderUpdated
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando um pedido na Fourthwall muda.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `order:updated` ou `OrderUpdated`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Donation

- Classe: gatilho
- Código: 24006
- Tipo: FourthwallDonation
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando alguém faz uma doação pela Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `donation` ou `Donation`. Um webhook sem tipo de evento é lido como doação.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Subscription Purchased

- Classe: gatilho
- Código: 24007
- Tipo: FourthwallSubscriptionPurchased
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando alguém compra uma assinatura na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `subscription:purchased` ou `SubscriptionPurchased`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Subscription Expired

- Classe: gatilho
- Código: 24008
- Tipo: FourthwallSubscriptionExpired
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando uma assinatura na Fourthwall termina.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `subscription:expired` ou `SubscriptionExpired`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Subscription Changed

- Classe: gatilho
- Código: 24009
- Tipo: FourthwallSubscriptionChanged
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando uma assinatura na Fourthwall muda.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `subscription:changed` ou `SubscriptionChanged`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Thank You Sent

- Classe: gatilho
- Código: 24010
- Tipo: FourthwallThankYouSent
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando a Fourthwall envia um bilhete de agradecimento.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `thank_you:sent` ou `ThankYouSent`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Newsletter Subscribed

- Classe: gatilho
- Código: 24011
- Tipo: FourthwallNewsletterSubscribed
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando alguém se inscreve no boletim na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `newsletter:subscribed` ou `NewsletterSubscribed`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Gift Draw Started

- Classe: gatilho
- Código: 24012
- Tipo: FourthwallGiftDrawStarted
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando um sorteio de presentes começa na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `gift_draw:started` ou `GiftDrawStarted`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.

## Fourthwall Gift Draw Ended

- Classe: gatilho
- Código: 24013
- Tipo: FourthwallGiftDrawEnded
- Categoria: Donations & Shops/Fourthwall
- Requisitos: o servidor HTTP rodando, com a Fourthwall enviando os webhooks para `/api/fourthwall`

Dispara quando um sorteio de presentes termina na Fourthwall.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os dados do evento achatados sob `fw.` (`fw.username`, `fw.offer.name`,
`fw.variants[0].quantity`), com `fw.shopId` e `fw.createdAt`; uma doação também tem `fw.donationId`.
As chaves de primeiro nível do próprio corpo também são mantidas.

### Quando

Quando a Fourthwall envia um evento `gift_draw:ended` ou `GiftDrawEnded`.

### Observações

- A Fourthwall publica no servidor HTTP, então ela precisa conseguir alcançar este computador.
