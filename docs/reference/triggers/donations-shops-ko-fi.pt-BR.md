# Donations & Shops / Ko-fi (gatilhos)

Pagamentos que o Ko-fi envia ao servidor HTTP do Streamerz: doações, primeiro pagamento e renovações de assinatura, pedidos da loja e encomendas.

## Kofi Donation

- Classe: gatilho
- Código: 7001
- Tipo: KofiDonation
- Categoria: Donations & Shops/Ko-fi
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Ko-fi enviado para ele

Dispara para uma doação do Ko-fi. Qualquer pagamento do Ko-fi que não seja assinatura, pedido da loja ou encomenda conta como doação.

### Campos

Nenhum.

### Argumentos

- `user`: o nome de quem enviou, `Anonymous` quando o Ko-fi não manda nenhum.
- `fromName`: o mesmo que `user`.
- `amount`: o valor como texto, como `5.00`. `0` quando falta.
- `currency`: o código da moeda. `USD` quando falta.
- `message`: a mensagem que a pessoa escreveu.
- `type`: o tipo do Ko-fi, como `Donation`.

### Quando

Quando o Ko-fi publica em `/kofi` (ou `/api/kofi`) e o `type` não é `Subscription`, `Shop Order` nem `Commission`. Um conteúdo sem `type` conta como doação.

### Observações

- O Ko-fi envia os dados como um campo de formulário `data`. O Streamerz lê isso e também um corpo JSON simples.
- O Streamerz ainda não verifica um token do Ko-fi. O webhook aceita qualquer POST nessa rota.

## Kofi Subscription

- Classe: gatilho
- Código: 7002
- Tipo: KofiSubscription
- Categoria: Donations & Shops/Ko-fi
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Ko-fi enviado para ele

Dispara no primeiro pagamento de uma assinatura do Ko-fi.

### Campos

Nenhum.

### Argumentos

Os mesmos de Kofi Donation.

### Quando

Quando o Ko-fi envia um conteúdo `Subscription` com `is_first_subscription_payment` verdadeiro.

### Observações

- Um conteúdo `Subscription` sem essa marca conta como renovação. Veja Kofi Resubscription.

## Kofi Resubscription

- Classe: gatilho
- Código: 7003
- Tipo: KofiResubscription
- Categoria: Donations & Shops/Ko-fi
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Ko-fi enviado para ele

Dispara em um pagamento de assinatura do Ko-fi depois do primeiro.

### Campos

Nenhum.

### Argumentos

Os mesmos de Kofi Donation.

### Quando

Quando o Ko-fi envia um conteúdo `Subscription` e `is_first_subscription_payment` não é verdadeiro.

### Observações

- O Streamerz ainda não verifica um token do Ko-fi. O webhook aceita qualquer POST nessa rota.

## Kofi Shop Order

- Classe: gatilho
- Código: 7004
- Tipo: KofiShopOrder
- Categoria: Donations & Shops/Ko-fi
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Ko-fi enviado para ele

Dispara para um pedido da loja do Ko-fi.

### Campos

Nenhum.

### Argumentos

Os mesmos de Kofi Donation.

### Quando

Quando o Ko-fi envia um conteúdo do tipo `Shop Order`.

### Observações

- O Streamerz ainda não verifica um token do Ko-fi. O webhook aceita qualquer POST nessa rota.

## Kofi Commission

- Classe: gatilho
- Código: 7005
- Tipo: KofiCommission
- Categoria: Donations & Shops/Ko-fi
- Requisitos: o servidor HTTP rodando (desligado por padrão, porta 7474) e o webhook do Ko-fi enviado para ele

Dispara para uma encomenda do Ko-fi.

### Campos

Nenhum.

### Argumentos

Os mesmos de Kofi Donation.

### Quando

Quando o Ko-fi envia um conteúdo do tipo `Commission`.

### Observações

- O Streamerz ainda não verifica um token do Ko-fi. O webhook aceita qualquer POST nessa rota.
