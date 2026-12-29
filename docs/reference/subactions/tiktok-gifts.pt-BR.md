# TikTok / Gifts (subações)

Os presentes enviados na live do TikTok que o Streamerz lê.

## Get Top Gifters

- Classe: subação
- Código: 43002
- Tipo: TikTokGetTopGifters
- Categoria: TikTok/Gifts
- Requisitos: nada de login. As contagens de presentes vêm da live do TikTok que o Streamerz lê.

Lê os espectadores que enviaram mais moedas na live e os coloca nos argumentos para as subações seguintes.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quantos | `count` | Quantos presenteadores ler, pelo menos 1. |

### Argumentos

- `topGifterCount`: quantos presenteadores foram encontrados. Pode ser menos que `count`.
- `topGifter0`, `topGifter1`...: o nome de cada um, do que mais enviou moedas para o que menos.
- `topGifter0UserId`, `topGifter1UserId`...: o ID de usuário de cada um.
- `topGifter0Coins`, `topGifter1Coins`...: as moedas que cada um enviou.

### Observações

- Presenteadores com o mesmo número de moedas são ordenados pelo nome.
- A lista é o que o Streamerz leu da live do TikTok até agora.
