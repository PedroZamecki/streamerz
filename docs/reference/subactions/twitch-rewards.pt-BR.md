# Twitch / Rewards (subações)

Subações que mudam as recompensas de pontos de canal da Twitch e os resgates delas. Só o dono do canal pode usá-las.

## Update Redemption Status

- Classe: subação
- Código: 11
- Tipo: RedemptionStatus
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Marca um resgate de pontos de canal como atendido ou cancelado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Situação | `status` | Uma escolha: 0 Atendido, 1 Cancelado. |

### Argumentos

Nenhum valor definido.

### Observações

- Quando `rewardId` ou `redemptionId` está vazio, a subação usa o argumento de mesmo nome. Para o resgate, `id` também serve. Assim ela age no resgate que iniciou a ação.

## Set Enabled State

- Classe: subação
- Código: 200
- Tipo: RewardSetEnabledState
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Liga ou desliga uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Estado | `state` | Uma escolha: 0 Ativar, 1 Desativar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Ativar liga a recompensa e Desativar a desliga.
- Alternar não é uma alternância de verdade. Ele desliga a recompensa, como Desativar.

## Set Paused State

- Classe: subação
- Código: 201
- Tipo: RewardSetPausedState
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Pausa ou retoma uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Estado | `state` | Uma escolha: 0 Ativar, 1 Desativar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Desativar pausa a recompensa e Ativar a retoma.
- Alternar retoma a recompensa, como Ativar. Não é uma alternância de verdade.

## Set Cost

- Classe: subação
- Código: 202
- Tipo: RewardSetCost
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define o custo de uma recompensa, em pontos de canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Custo | `cost` | Um número inteiro: o custo em pontos de canal. |
| Operação | `operator` | Uma escolha: 0 Definir, 1 Somar, 2 Subtrair. |

### Argumentos

Nenhum valor definido.

### Observações

- Somar e Subtrair mudam o custo atual da recompensa; o custo nunca fica abaixo de 1.

## Configure Rewards

- Classe: subação
- Código: 203
- Tipo: RewardConfigure
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch

Liga, desliga ou pausa várias recompensas de uma vez.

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

## Set Global Cooldown

- Classe: subação
- Código: 204
- Tipo: RewardSetCooldown
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define o tempo de recarga global de uma recompensa: o tempo até alguém poder resgatá-la de novo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Recarga (segundos) | `cooldown` | Um número inteiro: a recarga em segundos. |
| Somar | `additive` | Ligado ou desligado. É guardado, mas ainda não é usado. |

### Argumentos

Nenhum valor definido.

### Observações

- Uma recarga acima de 0 liga a recarga global. 0 a desliga.

## Set Title

- Classe: subação
- Código: 205
- Tipo: RewardSetTitle
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define o título de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Título | `title` | Texto: o novo título. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Set Prompt

- Classe: subação
- Código: 206
- Tipo: RewardSetPrompt
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define o texto que os espectadores veem ao resgatar uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Pergunta | `prompt` | Texto, com várias linhas: o novo texto. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Update

- Classe: subação
- Código: 207
- Tipo: RewardUpdate
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Atualiza título, texto e custo de uma recompensa em uma chamada.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Título | `title` | Texto: o novo título. |
| Pergunta | `prompt` | Texto, com várias linhas: o novo texto. |
| Custo | `cost` | Um número inteiro: o novo custo em pontos de canal. |
| Operação | `operator` | Uma escolha: 0 Definir, 1 Somar, 2 Subtrair. É guardada, mas ainda não é usada. |

### Argumentos

Nenhum valor definido.

### Observações

- Título, texto e custo são sempre enviados, mesmo vazios.
- A operação ainda não é usada: o custo é sempre definido.

## Get Reward Info

- Classe: subação
- Código: 208
- Tipo: RewardGetInfo
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Lê uma recompensa da Twitch e coloca as configurações dela nos argumentos.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |

### Argumentos

- `rewardId`: o ID da recompensa.
- `rewardTitle`: o título.
- `rewardCost`: o custo em pontos de canal.
- `rewardPrompt`: o texto para o espectador.
- `rewardBackgroundColor`: a cor de fundo.
- `rewardEnabled`: verdadeiro quando a recompensa está ligada.
- `rewardPaused`: verdadeiro quando a recompensa está pausada.
- `rewardSkipRequestQueue`: verdadeiro quando os resgates pulam a fila de pedidos.
- `rewardGlobalCooldown`: a recarga global, em segundos.
- `rewardMaxPerStream`: o máximo de resgates por live.
- `rewardMaxPerUserPerStream`: o máximo de resgates por usuário em cada live.

### Observações

- Quando a Twitch não devolve a recompensa, nenhum argumento é definido.

## Reset Reward Counter

- Classe: subação
- Código: 209
- Tipo: RewardResetCounter
- Categoria: Twitch/Rewards
- Requisitos: nada: as contagens são do Streamerz

Zera a contagem de resgates de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- A contagem é a que o Streamerz mantém: cada Reward Redemption conta e informa `counter` e `userCounter`.

## Reset Reward User Counters

- Classe: subação
- Código: 210
- Tipo: RewardResetUserCounters
- Categoria: Twitch/Rewards
- Requisitos: nada: as contagens são do Streamerz

Zera as contagens de resgate de todos os usuários de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- A contagem de cada usuário para a recompensa recomeça; a da própria recompensa fica. Cada Reward Redemption informa `userCounter`.

## Set Group Enabled State

- Classe: subação
- Código: 211
- Tipo: RewardSetGroupEnabledState
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch

Liga ou desliga as recompensas de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do grupo | `groupName` | Texto: o nome do grupo. |
| Estado | `state` | Uma escolha: 0 Ativar, 1 Desativar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- O grupo de uma recompensa é definido na página Recompensas. Só as recompensas criadas pelo Streamerz podem ser mudadas: as outras do grupo ficam como estão, com uma linha no registro.

## Set Group Paused State

- Classe: subação
- Código: 212
- Tipo: RewardSetGroupPausedState
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch

Pausa ou retoma as recompensas de um grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do grupo | `groupName` | Texto: o nome do grupo. |
| Estado | `state` | Uma escolha: 0 Ativar, 1 Desativar, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- O grupo de uma recompensa é definido na página Recompensas. Só as recompensas criadas pelo Streamerz podem ser mudadas: as outras do grupo ficam como estão, com uma linha no registro.

## Set Background Color

- Classe: subação
- Código: 213
- Tipo: RewardSetBackgroundColor
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define a cor de fundo de uma recompensa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Cor de fundo | `backgroundColor` | Texto: a cor. As variáveis são preenchidas primeiro. |
| Aleatório | `random` | Ligado ou desligado. É guardado, mas ainda não é usado. |

### Argumentos

Nenhum valor definido.

### Observações

- A cor é enviada como foi escrita.
- Aleatório ainda não é usado.

## Set Max per User per Stream

- Classe: subação
- Código: 214
- Tipo: RewardSetMaxPerUserPerStream
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define quantas vezes um usuário pode resgatar uma recompensa em uma live.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Máximo de resgates | `redeems` | Um número inteiro: o limite por usuário. |
| Somar | `additive` | Ligado ou desligado. É guardado, mas ainda não é usado. |

### Argumentos

Nenhum valor definido.

### Observações

- Um número acima de 0 liga o limite. 0 o desliga.

## Set Max Per Stream

- Classe: subação
- Código: 215
- Tipo: RewardSetMaxPerStream
- Categoria: Twitch/Rewards
- Requisitos: o login do streamer na Twitch (só o dono do canal pode fazer isso)

Define quantas vezes uma recompensa pode ser resgatada em uma live, somando todo mundo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da recompensa | `rewardId` | Texto: o ID da recompensa. As variáveis são preenchidas primeiro. |
| Máximo de resgates | `redeems` | Um número inteiro: o limite da live. |
| Somar | `additive` | Ligado ou desligado. É guardado, mas ainda não é usado. |

### Argumentos

Nenhum valor definido.

### Observações

- Um número acima de 0 liga o limite. 0 o desliga.

## Create Reward

- Classe: subação
- Código: 99522
- Tipo: TwitchCreateReward
- Categoria: Twitch/Rewards
- Requisitos: um login na Twitch como dono do canal (o streamer)

Cria uma recompensa de pontos de canal. O Streamerz pode mudar e apagar as recompensas que criou. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Título | `title` | O título. As variáveis são preenchidas primeiro. |
| Custo | `cost` | Quanto custa, em pontos. |
| Descrição | `prompt` | O que a recompensa diz aos espectadores. Opcional. |
| O espectador digita uma mensagem | `inputRequired` | Ligado: o espectador digita uma mensagem para resgatar. |
| Cor | `backgroundColor` | A cor da recompensa, escolhida. Vazio: a da própria plataforma. |
| Ligado | `enabled` | Ligado: os espectadores podem resgatar na hora. |

### Argumentos

- `rewardId`: o ID da nova recompensa.

## Delete Reward

- Classe: subação
- Código: 99523
- Tipo: TwitchDeleteReward
- Categoria: Twitch/Rewards
- Requisitos: um login na Twitch como dono do canal (o streamer)

Apaga uma recompensa de pontos de canal. A Twitch só deixa um app apagar as recompensas que ele criou. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Recompensa | `rewardId` | A recompensa, escolhida entre as do canal (ou o ID digitado). |

### Argumentos

Nenhum valor definido.
