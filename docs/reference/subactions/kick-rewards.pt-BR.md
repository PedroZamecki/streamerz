# Kick / Rewards (subações)

Recompensas de pontos de canal na Kick: ligar e desligar, pausar, mudar custo, título, descrição e cor, e lê-las.

## Set Enabled State

- Classe: subação
- Código: 35101
- Tipo: KickChannelRewardSetEnabledState
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Liga ou desliga uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Estado | `state` | Ligado ativa a recompensa, desligado a desativa. Veja Observações. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

### Observações

- A Kick só deixa o app que criou uma recompensa mudá-la.
- Marcado ativa a recompensa, desmarcado a desativa. Um número também funciona, como o Streamer.bot o guarda: 0 ativa, 1 desativa, qualquer outro valor inverte.

## Set Paused State

- Classe: subação
- Código: 35102
- Tipo: KickChannelRewardSetPausedState
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Pausa ou retoma uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Estado | `state` | Ligado pausa a recompensa, desligado a retoma. Veja Observações. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

### Observações

- Marcado pausa a recompensa, desmarcado a retoma. Um número também funciona: 0 pausa, 1 retoma, qualquer outro valor inverte.

## Set Cost

- Classe: subação
- Código: 35103
- Tipo: KickChannelRewardSetCost
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Define o custo de uma recompensa em pontos, ou soma ou subtrai dele.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Custo | `cost` | O número de pontos. |
| Operador | `operator` | 0 define o custo, 1 soma ao custo atual, 2 subtrai dele. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

### Observações

- O custo nunca fica abaixo de 1.

## Set Title

- Classe: subação
- Código: 35105
- Tipo: KickChannelRewardSetTitle
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Muda o título de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Título | `title` | O novo título. As variáveis são preenchidas primeiro. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

## Set Description

- Classe: subação
- Código: 35106
- Tipo: KickChannelRewardSetDescription
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Muda a descrição de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Descrição | `description` | A nova descrição. As variáveis são preenchidas primeiro. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

## Configure Rewards

- Classe: subação
- Código: 35104
- Tipo: KickChannelRewardConfigure
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Desativa as recompensas que não estão configuradas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ligar | `enable` | As recompensas a ligar (e retomar), uma por linha, pelo nome ou ID. |
| Pausar | `pause` | As recompensas a ligar e pausar, uma por linha. |
| Desligar | `disable` | As recompensas a desligar, uma por linha. |
| Desligar as outras | `disableNotConfigured` | Ligado: todas as outras recompensas que o Streamerz pode mudar são desligadas. |

### Argumentos

Nenhum valor definido.

### Observações

- Twitch e Kick só deixam um app mudar as recompensas que ele criou, então só essas mudam; as outras ficam como estão.
- O Streamer.bot guarda essas listas no editor dele, e uma exportação não as leva: um Configure Rewards importado começa com listas vazias.

## Update

- Classe: subação
- Código: 35107
- Tipo: KickChannelRewardUpdate
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Muda o custo, o título e a descrição de uma recompensa de uma vez.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Título | `title` | O novo título. Vazio, o título fica como está. |
| Descrição | `description` | A nova descrição. Vazia, a descrição fica como está. |
| Custo | `cost` | O número de pontos. |
| Operador | `operator` | 0 define o custo, 1 soma ao custo atual, 2 subtrai dele. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

### Observações

- O custo é sempre enviado. Para manter o custo atual mudando só o título ou a descrição, use o operador 1 com custo 0.
- O custo nunca fica abaixo de 1.

## Get Reward Info

- Classe: subação
- Código: 35108
- Tipo: KickChannelRewardGetInfo
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Lê uma recompensa e coloca os dados dela nos argumentos, para as subações seguintes.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a ler. Variáveis como `%user%` são preenchidas primeiro. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.
- `rewardTitle`: o título.
- `rewardPrompt`: a descrição.
- `rewardCost`: o custo em pontos.
- `rewardBackgroundColor`: a cor de fundo.
- `rewardEnabled`: se a recompensa está ativada.
- `rewardPaused`: se a recompensa está pausada.
- `rewardSkipRequestQueue`: se os resgates pulam a fila de pedidos.
- `rewardIsOurs`: sempre verdadeiro na Kick.

### Observações

- Se a recompensa não é encontrada, nada é acrescentado e o erro vai para o registro.

## Reset Reward Counter

- Classe: subação
- Código: 35109
- Tipo: KickChannelRewardResetCounter
- Categoria: Kick/Rewards
- Requisitos: nada: as contagens são do Streamerz

Zera o contador de resgates de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick. |

### Argumentos

Nenhum valor definido.

### Observações

- A contagem é a que o Streamerz mantém: cada Reward Redemption conta e informa `counter` e `userCounter`.

## Reset Reward User Counters

- Classe: subação
- Código: 35110
- Tipo: KickChannelRewardResetUserCounters
- Categoria: Kick/Rewards
- Requisitos: nada: as contagens são do Streamerz

Zera os contadores de resgate por usuário de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick. |

### Argumentos

Nenhum valor definido.

### Observações

- A contagem de cada usuário para a recompensa recomeça; a da própria recompensa fica. Cada Reward Redemption informa `userCounter`.

## Set Group Enabled State

- Classe: subação
- Código: 35111
- Tipo: KickChannelRewardSetGroupEnabledState
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Liga ou desliga todas as recompensas de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do grupo | `groupName` | O nome do grupo de recompensas. |
| Estado | `state` | Ligado ativa o grupo, desligado o desativa. |

### Argumentos

Nenhum valor definido.

### Observações

- O grupo de uma recompensa é definido na página Recompensas. Só as recompensas criadas pelo Streamerz podem ser mudadas: as outras do grupo ficam como estão, com uma linha no registro.

## Set Group Paused State

- Classe: subação
- Código: 35112
- Tipo: KickChannelRewardSetGroupPausedState
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Pausa ou retoma todas as recompensas de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do grupo | `groupName` | O nome do grupo de recompensas. |
| Estado | `state` | Ligado pausa o grupo, desligado o retoma. |

### Argumentos

Nenhum valor definido.

### Observações

- O grupo de uma recompensa é definido na página Recompensas. Só as recompensas criadas pelo Streamerz podem ser mudadas: as outras do grupo ficam como estão, com uma linha no registro.

## Set Background Color

- Classe: subação
- Código: 35113
- Tipo: KickChannelRewardSetBackgroundColor
- Categoria: Kick/Rewards
- Requisitos: um login na Kick como streamer

Muda a cor de fundo de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | A recompensa da Kick a mudar. Variáveis como `%user%` são preenchidas primeiro. |
| Cor de fundo | `backgroundColor` | Uma cor do seletor, como `#AARRGGBB`. As variáveis são preenchidas primeiro. |
| Aleatório | `random` | Ligado sorteia uma cor, e o campo de cor de fundo não é usado. |

### Argumentos

- `rewardId`: o ID da recompensa, depois de preenchidas as variáveis.

### Observações

- A Kick aceita `#RRGGBB`, então os dígitos de transparência de uma cor escolhida são descartados. O `#` é opcional.

## Accept Redemption

- Classe: subação
- Código: 99601
- Tipo: KickAcceptRedemption
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Aceita um resgate de recompensa da Kick. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Resgate | `redemptionId` | O ID do resgate. Vazio: o resgate mais novo em espera da recompensa que iniciou a ação, do mesmo espectador (o chat da Kick não diz qual foi). |

### Argumentos

- `redemptionResult`: verdadeiro quando a Kick aceitou.
- `redemptionId`: o resgate.

### Observações

- A Kick só deixa um app aceitar os resgates das recompensas que ele criou.

## Reject Redemption

- Classe: subação
- Código: 99602
- Tipo: KickRejectRedemption
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Recusa um resgate de recompensa da Kick, devolvendo os pontos. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Resgate | `redemptionId` | O ID do resgate. Vazio: o resgate mais novo em espera da recompensa que iniciou a ação, do mesmo espectador. |

### Argumentos

- `redemptionResult`: verdadeiro quando a Kick aceitou.
- `redemptionId`: o resgate.

### Observações

- A Kick só deixa um app recusar os resgates das recompensas que ele criou.

## Create Reward

- Classe: subação
- Código: 99603
- Tipo: KickCreateReward
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Cria uma recompensa de canal na Kick (até 50 por canal). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O título. As variáveis são preenchidas primeiro. |
| Custo | `cost` | Quanto custa, em pontos. |
| Descrição | `description` | O que a recompensa diz aos espectadores. Opcional. |
| O espectador digita uma mensagem | `inputRequired` | Ligado: o espectador digita uma mensagem para resgatar. |
| Cor | `backgroundColor` | A cor da recompensa, escolhida. Vazio: a da própria plataforma. |
| Ligado | `enabled` | Ligado: os espectadores podem resgatar na hora. |

### Argumentos

- `rewardId`: o ID da nova recompensa.

## Delete Reward

- Classe: subação
- Código: 99604
- Tipo: KickDeleteReward
- Categoria: Kick/Rewards
- Requisitos: o login do streamer na Kick

Apaga uma recompensa de canal da Kick. A Kick só deixa um app apagar as recompensas que ele criou. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa | `rewardId` | A recompensa, escolhida entre as do canal (ou o ID digitado). |

### Argumentos

Nenhum valor definido.
