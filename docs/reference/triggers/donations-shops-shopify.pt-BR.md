# Donations & Shops / Shopify (gatilhos)

Eventos de pedidos da loja enviados pela Shopify ao servidor HTTP do Streamerz.

## Shopify Order Created

- Classe: gatilho
- Código: 13001
- Tipo: ShopifyOrderCreated
- Categoria: Donations & Shops/Shopify
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook da Shopify enviado para ele

Dispara quando um pedido da Shopify é criado.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: o pedido achatado sob `shopify.` (`shopify.total_price`,
`shopify.line_items[0].title`...) e `shopify.event` (o tópico). As chaves de primeiro nível do corpo também são mantidas.
também.

### Quando

Quando a Shopify publica em `/shopify` (ou `/api/shopify`) com um `topic` diferente de `orders/paid` e `OrderPaid`. Um corpo sem `topic` conta como pedido criado.

### Observações

- O Streamerz lê o tópico de uma chave `topic` no corpo JSON. O cabeçalho de tópico que a Shopify envia não é lido.

## Shopify Order Paid

- Classe: gatilho
- Código: 13002
- Tipo: ShopifyOrderPaid
- Categoria: Donations & Shops/Shopify
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook da Shopify enviado para ele

Dispara quando um pedido da Shopify é pago.

### Campos

Nenhum.

### Argumentos

Os nomes do Streamer.bot: o pedido achatado sob `shopify.` (`shopify.total_price`,
`shopify.line_items[0].title`...) e `shopify.event` (o tópico). As chaves de primeiro nível do corpo também são mantidas.
também.

### Quando

Quando a Shopify publica em `/shopify` (ou `/api/shopify`) com um `topic` `orders/paid` ou `OrderPaid`.

### Observações

- O Streamerz lê o tópico de uma chave `topic` no corpo JSON. O cabeçalho de tópico que a Shopify envia não é lido.
