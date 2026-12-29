# Donations & Shops / Throne (gatilhos)

Eventos do Throne, o serviço de lista de desejos e presentes. O Throne os envia ao Streamerz por webhook.

## Throne Gift Purchased

- Classe: gatilho
- Código: 37001
- Tipo: ThroneGiftPurchased
- Categoria: Donations & Shops/Throne
- Requisitos: o servidor HTTP local rodando e o Throne enviando os webhooks para ele

Dispara quando um espectador compra um presente de uma lista de desejos do Throne.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: os campos do presente achatados sob `throne.` (`throne.gifterLogin`,
`throne.itemName`, `throne.price`...). As chaves de primeiro nível do corpo também são mantidas.

### Quando

Dispara quando o evento do webhook é `GiftPurchased`, ou quando não é nenhum dos outros eventos do Throne.

### Observações

- O servidor HTTP local fica desligado até ser iniciado. Ele escuta em `127.0.0.1`, porta `7474`, a menos que as configurações mudem.
- O Streamerz não verifica um segredo nesses webhooks. Requisições de uma página de navegador em outro site são recusadas.

## Throne Contribution Purchased

- Classe: gatilho
- Código: 37002
- Tipo: ThroneContributionPurchased
- Categoria: Donations & Shops/Throne
- Requisitos: o servidor HTTP local rodando e o Throne enviando os webhooks para ele

Dispara quando um espectador faz uma contribuição no Throne.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Throne enviou.

### Quando

Dispara quando o evento do webhook é `contribution:purchased` ou `ContributionPurchased`.

### Observações

Nenhum.

## Throne Gift Crowdfunded

- Classe: gatilho
- Código: 37003
- Tipo: ThroneGiftCrowdfunded
- Categoria: Donations & Shops/Throne
- Requisitos: o servidor HTTP local rodando e o Throne enviando os webhooks para ele

Dispara quando um presente é financiado coletivamente no Throne.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Throne enviou.

### Quando

Dispara quando o evento do webhook é `gift:crowdfunded` ou `GiftCrowdfunded`.

### Observações

Nenhum.
