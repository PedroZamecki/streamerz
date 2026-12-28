# Donations & Shops / StreamElements (gatilhos)

Doações, produtos e a conexão com o StreamElements. Conecte com um token do StreamElements na página Doações ou envie os eventos ao servidor HTTP.

## Tip

- Classe: gatilho
- Código: 1201
- Tipo: StreamElementsTip
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação a cada doação. Qualquer evento do StreamElements que não seja de produto nem de conexão conta como doação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Valor mínimo (0: nenhum) | `min` | O menor valor que corresponde. 0 significa sem limite inferior. |
| Valor máximo (0: nenhum) | `max` | O maior valor que corresponde. 0 significa sem limite superior. |

### Argumentos

- `tipUsername`: o nome de quem doou.
- `tipAvatar`: o avatar de quem doou.
- `tipAmount`: o valor doado.
- `tipCurrency`: a moeda.
- `tipMessage`: a mensagem da doação.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada doação que chega, quando o valor está na faixa definida.

### Observações

- Só com Máx definido, o valor precisa ser exatamente esse. Só com Mín definido, precisa ser no mínimo esse.

## Merch

- Classe: gatilho
- Código: 1202
- Tipo: StreamElementsMerch
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação a cada compra de produto.

### Campos

Nenhum.

### Argumentos

- `merchUsername`: o nome de quem comprou.
- `merchAvatar`: o avatar de quem comprou.
- `merchAmount`: o valor pago.
- `merchCurrency`: a moeda.
- `merchMessage`: a mensagem da compra.
- `merchQuantity`: a quantidade do evento, ou o total das quantidades dos itens quando o evento não tem.
- `merchItems`: o número de itens.
- `merchItem0.name`, `merchItem0.price` e `merchItem0.quantity`, e o mesmo para `merchItem1` em diante.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada compra de produto que chega.

## Connected

- Classe: gatilho
- Código: 1203
- Tipo: StreamElementsConnected
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação quando o Streamerz conecta ao StreamElements.

### Campos

Nenhum.

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Quando a conexão com o StreamElements sobe, ou um evento `connected` chega no webhook.

### Observações

- Connected e Authenticated disparam juntos quando a conexão faz login com o token.

## Disconnected

- Classe: gatilho
- Código: 1204
- Tipo: StreamElementsDisconnected
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação quando a conexão com o StreamElements cai.

### Campos

Nenhum.

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Quando uma conexão que estava de pé cai, ou um evento `disconnected` chega no webhook.

### Observações

- O Streamerz tenta conectar de novo um minuto depois de uma queda.

## Authenticated

- Classe: gatilho
- Código: 1205
- Tipo: StreamElementsAuthenticated
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação quando a conexão com o StreamElements faz login com o token.

### Campos

Nenhum.

### Argumentos

Nenhum além dos que todo gatilho recebe: `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Quando a conexão faz login, ou um evento `authenticated` chega no webhook. Dispara junto com Connected.

## Redemption

- Classe: gatilho
- Código: 1206
- Tipo: StreamElementsRedemption
- Categoria: Donations & Shops/StreamElements
- Requisitos: um token do StreamElements na página Doações, ou o servidor HTTP para webhooks

Inicia uma ação quando um espectador resgata um item da loja de fidelidade do StreamElements.

### Campos

Nenhum.

### Argumentos

- `redemptionUsername`: o nome do espectador que resgatou o item.
- `redemptionAvatar`: a URL do avatar do espectador, se enviada.
- `redemptionItem`: o nome do item resgatado.
- `redemptionAmount`: o custo do resgate em pontos.
- `redemptionMessage`: o texto ou mensagem do espectador, se houver.
- `redemptionId`: o ID do evento de resgate, se enviado.
- `isTest`: verdadeiro para alertas de teste e eventos emulados.
- Além de `triggerId`, `triggerName`, `triggerCategory` e `eventSource`.

### Quando

Cada evento `redemption` da loja de fidelidade do StreamElements.
