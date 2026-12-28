# Donations & Shops / Streamloots (gatilhos)

Eventos do Streamloots, a loja de cartas e pacotes. O Streamloots os envia ao Streamerz por webhook.

## Stream Loots Pack Purchased

- Classe: gatilho
- Código: 36001
- Tipo: StreamLootsPackPurchased
- Categoria: Donations & Shops/Streamloots
- Requisitos: o servidor HTTP local rodando e o Streamloots enviando os webhooks para ele

Dispara quando um espectador compra um pacote do Streamloots.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Streamloots enviou. O Streamerz não os renomeia.

### Quando

Dispara quando chega um webhook com um `type` (ou `event`) que não é de nenhum dos outros eventos do Streamloots.

### Observações

- O servidor HTTP local fica desligado até ser iniciado. Ele escuta em `127.0.0.1`, porta `7474`, a menos que as configurações mudem.
- O Streamerz não verifica um segredo nesses webhooks. Requisições de uma página de navegador em outro site são recusadas.

## Stream Loots Pack Gifted

- Classe: gatilho
- Código: 36002
- Tipo: StreamLootsPackGifted
- Categoria: Donations & Shops/Streamloots
- Requisitos: o servidor HTTP local rodando e o Streamloots enviando os webhooks para ele

Dispara quando um espectador presenteia alguém com um pacote do Streamloots.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Streamloots enviou.

### Quando

Dispara quando o evento do webhook é `pack:gifted` ou `PackGifted`.

### Observações

Nenhum.

## Stream Loots Card Redeemed

- Classe: gatilho
- Código: 36003
- Tipo: StreamLootsCardRedeemed
- Categoria: Donations & Shops/Streamloots
- Requisitos: o servidor HTTP local rodando e o Streamloots enviando os webhooks para ele

Dispara quando um espectador resgata uma carta.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Streamloots enviou.

### Quando

Dispara quando o evento do webhook é `card:redeemed` ou `CardRedeemed`.

### Observações

Nenhum.

## Stream Loots Reaction

- Classe: gatilho
- Código: 36004
- Tipo: StreamLootsReaction
- Categoria: Donations & Shops/Streamloots
- Requisitos: o servidor HTTP local rodando e o Streamloots enviando os webhooks para ele

Dispara quando um espectador envia uma reação no Streamloots.

### Campos

Nenhum.

### Argumentos

Os campos do JSON do webhook, como o Streamloots enviou.

### Quando

Dispara quando o evento do webhook é `reaction` ou `Reaction`.

### Observações

Nenhum.
