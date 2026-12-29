# Kick / Ads (subações)

Subações para anúncios e intervalos comerciais da Kick.

## Run Commercial

- Classe: subação
- Código: 35050
- Tipo: KickRunCommercial
- Categoria: Kick/Ads
- Requisitos: um login de streamer na Kick com o escopo ads:write

Dispara um intervalo comercial na live da Kick.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Duração (segundos) | `duration` | Duração do intervalo comercial em segundos (de 7 a 90). |

### Argumentos

- `commercialSuccess`: verdadeiro quando a Kick aceita o pedido de comercial.
- `adBreakId`: o UUID do intervalo disparado.
- `adDuration`: a duração programada em segundos.

### Observações

- O canal precisa estar ao vivo e inscrito no programa de receita de anúncios da Kick.
- A duração é limitada entre 7 e 90 segundos.

## Get Ad Status

- Classe: subação
- Código: 35051
- Tipo: KickGetAdStatus
- Categoria: Kick/Ads
- Requisitos: um login de streamer na Kick com o escopo ads:read

Consulta a disponibilidade, o bloqueio e os tempos de recarga dos intervalos comerciais.

### Campos

Nenhum.

### Argumentos

- `adStatusSuccess`: verdadeiro quando o status foi obtido.
- `optedIn`: se o canal está inscrito no programa de anúncios.
- `adsBlocked`: se os intervalos comerciais estão bloqueados agora.
- `autoAdsActive`: se os anúncios automáticos programados estão ativos.
- `remainingAdBreaks`: quantos intervalos ainda são permitidos na janela atual.
