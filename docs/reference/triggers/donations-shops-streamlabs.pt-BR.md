# Donations & Shops / Streamlabs (gatilhos)

Doações, doações de caridade e produtos enviados pelo Streamlabs, e o estado da conexão.

Os eventos do Streamlabs chegam ao Streamerz de dois jeitos: pelo socket do Streamlabs (com um token da API de socket definido em Doações) e pelo webhook local (`/api/streamlabs`). Os dois iniciam os mesmos gatilhos.

## Donation

- Classe: gatilho
- Código: 201
- Tipo: StreamlabsDonation
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações, ou eventos do Streamlabs publicados no webhook

Inicia as ações dele a cada doação do Streamlabs.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Valor mínimo (0: nenhum) | `min` | O menor valor para disparar. 0: sem mínimo. |
| Valor máximo (0: nenhum) | `max` | Com Mín em 0 ou vazio, dispara só para exatamente este valor. Com Mín definido, é o topo da faixa. 0: sem máximo. |

### Argumentos

- `donationFrom`: quem doou.
- `donationAmount`: o valor, como número.
- `donationCurrency`: a moeda.
- `donationFormattedAmount`: o valor como o Streamlabs o formata.
- `donationMessage`: a mensagem da doação.

### Quando

Quando o Streamlabs envia uma doação, pelo socket ou ao webhook. Uma mensagem do socket com várias doações inicia o gatilho uma vez para cada. Só doações dentro da faixa de valor do gatilho o iniciam.

### Observações

- Sem Mín nem Máx definidos, toda doação inicia o gatilho.

## Merchandise

- Classe: gatilho
- Código: 202
- Tipo: StreamlabsMerchandise
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações, ou eventos do Streamlabs publicados no webhook

Inicia as ações dele a cada compra de produto pelo Streamlabs.

### Campos

Nenhum.

### Argumentos

- `merchandiseFrom`: quem comprou o item.
- `merchandiseMessage`: a mensagem da compra.
- `merchandiseProduct`: o produto comprado.
- `merchandiseImageUrl`: a imagem do produto.
- `merchandiseImageEscaped`: o endereço da imagem, codificado para URL.

### Quando

Quando o Streamlabs envia uma compra de produto, pelo socket ou ao webhook.

## Connected

- Classe: gatilho
- Código: 203
- Tipo: StreamlabsConnected
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações

Inicia as ações dele quando o socket do Streamlabs conecta.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Quando o socket do Streamlabs conecta e o Streamlabs aceita o token. Um evento do Streamlabs publicado no webhook com o tipo `connected` também o inicia.

### Observações

- O socket tenta de novo um minuto depois de cair, então isto dispara de novo a cada reconexão.

## Disconnected

- Classe: gatilho
- Código: 204
- Tipo: StreamlabsDisconnected
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações

Inicia as ações dele quando o socket do Streamlabs cai.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Quando o socket do Streamlabs fecha depois de ter conectado. Uma tentativa de conexão que falha não conta. Um evento do Streamlabs publicado no webhook com o tipo `disconnected` também o inicia.

### Observações

- O Streamerz tenta conectar de novo um minuto depois.

## Charity Donation

- Classe: gatilho
- Código: 205
- Tipo: StreamlabsCharityDonation
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações, ou eventos do Streamlabs publicados no webhook

Inicia as ações dele a cada doação de caridade do Streamlabs.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Valor mínimo (0: nenhum) | `min` | O menor valor para disparar. 0: sem mínimo. |
| Valor máximo (0: nenhum) | `max` | Com Mín em 0 ou vazio, dispara só para exatamente este valor. Com Mín definido, é o topo da faixa. 0: sem máximo. |

### Argumentos

- `charityDonationFrom`: quem doou.
- `charityDonationAmount`: o valor, como número.
- `charityDonationCurrency`: a moeda.
- `charityDonationFormattedAmount`: o valor como o Streamlabs o formata.
- `charityDonationMessage`: a mensagem da doação.
- `charityDonationGif`: o GIF enviado com a doação.
- `charityDonationIconClassName`: o nome da classe do ícone.
- `charityDonationCreatedAt`: quando a doação foi feita.

### Quando

Quando o Streamlabs envia uma doação de caridade, pelo socket ou ao webhook (tipo `streamlabscharitydonation` ou `charity`). Só doações dentro da faixa de valor do gatilho o iniciam.

## Authenticated

- Classe: gatilho
- Código: 206
- Tipo: StreamlabsAuthenticated
- Categoria: Donations & Shops/Streamlabs
- Requisitos: um token da API de socket do Streamlabs em Doações

Inicia as ações dele quando o Streamlabs aceita o token da API de socket.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Quando

Quando o socket do Streamlabs conecta. Dispara junto com Connected, logo depois. Um evento do Streamlabs publicado no webhook com o tipo `authenticated` também o inicia.

### Observações

- O Streamlabs confere o token antes de deixar o socket conectar, então este é o momento em que se sabe que o token funciona.
