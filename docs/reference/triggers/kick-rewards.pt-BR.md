# Kick / Rewards (gatilhos)

Gatilhos para as recompensas do canal na Kick.

## Reward Redemption

- Classe: gatilho
- Código: 35024
- Tipo: KickRewardRedemption
- Categoria: Kick/Rewards
- Requisitos: um canal da Kick e a Kick conectada

Dispara quando alguém resgata uma recompensa do canal na Kick.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa (nenhuma: qualquer) | `rewardId` | A recompensa a que isto se aplica: escolhida entre as recompensas do canal (encontradas quando conectado) ou digitada, por nome ou ID. Vazio: qualquer recompensa. |

### Argumentos

- `user`, `userName`, `userId`, `userType`: quem resgatou a recompensa.
- `reward.id`, `rewardId`: o ID da recompensa.
- `reward.title`: o título da recompensa.
- `reward.backgroundColor`: a cor da recompensa.
- `userInput`: o texto que a pessoa digitou para a recompensa, se houver.
- `rawInput`, `rawInputEscaped`, `rawInputUrlEncoded`: o mesmo texto, puro, com escape e codificado para URL.
- `broadcastUser`, `broadcastUsername`, `broadcastUserId`: o streamer.
- `counter`, `userCounter`: quantas vezes a recompensa foi resgatada, e por esta pessoa (contagens do Streamerz; Reset Reward Counter as zera).

### Quando

Quando a Kick informa um resgate de recompensa.
