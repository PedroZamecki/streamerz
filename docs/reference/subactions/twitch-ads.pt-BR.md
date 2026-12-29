# Twitch / Ads (subações)

Anúncios na Twitch: rodar um comercial, adiar o próximo anúncio e ler a programação de anúncios.

## Run Commercial

- Classe: subação
- Código: 19
- Tipo: RunCommercial
- Categoria: Twitch/Ads
- Requisitos: um login na Twitch como dono do canal (o streamer)

Inicia um intervalo comercial no canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Duração (segundos) | `duration` | A duração do intervalo, em segundos. |

### Argumentos

Nenhum valor definido.

### Observações

- Uma duração 0 (ou nenhuma) roda um intervalo de 30 segundos.

## Snooze Ad

- Classe: subação
- Código: 555
- Tipo: TwitchSnoozeAd
- Categoria: Twitch/Ads
- Requisitos: um login na Twitch como dono do canal (o streamer)

Adia o próximo anúncio.

### Campos

Nenhum.

### Argumentos

- `snooze.success`: verdadeiro quando a Twitch aceitou o adiamento, senão falso.

## Get Ad Schedule

- Classe: subação
- Código: 556
- Tipo: TwitchGetAdSchedule
- Categoria: Twitch/Ads
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lê a programação de anúncios do canal.

### Campos

Nenhum.

### Argumentos

- `prerollFree`: verdadeiro quando o tempo sem pre-roll é maior que 0, senão falso.
- `prerollFreeSeconds`: o tempo sem pre-roll, em segundos.
- `snoozeCount`: quantas vezes o próximo anúncio foi adiado.
- `adScheduleNextAdAt`: quando roda o próximo anúncio, como a Twitch informa.

## Get Pre-roll Free Time

- Classe: subação
- Código: 557
- Tipo: TwitchGetPreRollFreeTime
- Categoria: Twitch/Ads
- Requisitos: um login na Twitch como dono do canal (o streamer)

Lê o tempo sem pre-roll do canal, os segundos sem anúncio pre-roll no começo da transmissão para um espectador.

### Campos

Nenhum.

### Argumentos

- `prerollFree`: verdadeiro quando o tempo sem pre-roll é maior que 0, senão falso.
- `prerollFreeSeconds`: o tempo sem pre-roll, em segundos.
