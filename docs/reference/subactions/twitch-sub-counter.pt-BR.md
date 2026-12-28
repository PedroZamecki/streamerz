# Twitch / Sub Counter (subações)

O contador de inscrições: a contagem corrente de inscrições do canal, guardada pelo Streamerz. Inscrições, reinscrições e inscrições presenteadas da Twitch somam nele.

## Get Twitch Sub Counter Count

- Classe: subação
- Código: 551
- Tipo: TwitchGetSubCounterCount
- Categoria: Twitch/Sub Counter
- Requisitos: nada

Lê o contador de inscrições e a configuração de reinício dele. Não chama a Twitch.

### Campos

Nenhum.

### Argumentos

- `subCounter.count`: a contagem atual.
- `subCounter.rollover`: a contagem em que o contador recomeça (0 significa que nunca recomeça).
- `subCounter.rolloverCount`: quantas vezes o contador recomeçou.

### Observações

- A contagem fica no Streamerz, então funciona sem login na Twitch.

## Set Twitch Sub Counter Count

- Classe: subação
- Código: 552
- Tipo: TwitchSetSubCounterCount
- Categoria: Twitch/Sub Counter
- Requisitos: nada

Define o contador de inscrições com um número inteiro. Não chama a Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Valor | `value` | Um número inteiro. |

### Argumentos

- `setResult`: verdadeiro quando o valor era um número inteiro e a contagem foi definida, falso caso contrário.

### Observações

- Um valor que não é um número inteiro deixa a contagem como estava.
