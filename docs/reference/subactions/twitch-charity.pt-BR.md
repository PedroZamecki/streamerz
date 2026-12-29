# Twitch / Charity (subações)

Campanhas de caridade na Twitch.

## Get Latest Charity Campaign

- Classe: subação
- Código: 25
- Tipo: TwitchGetCharityCampaign
- Categoria: Twitch/Charity
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lê a campanha de caridade mais recente do canal e acrescenta os dados dela aos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Texto | `text` | Guardado com a subação. |
| Conta preferida | `preferredAccount` | Guardado com a subação. |
| Cor | `color` | Guardado com a subação. |

### Argumentos

- `campaignId`: o ID da campanha.
- `charity.name`, `charity.description`, `charity.logoUrl`, `charity.websiteUrl`: os dados da instituição.
- `currentAmount`, `targetAmount`: o valor arrecadado e a meta, como números simples.

### Observações

- `text`, `preferredAccount` e `color` ainda não são lidos.
