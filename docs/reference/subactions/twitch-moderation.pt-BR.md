# Twitch / Moderation (subações)

Ferramentas de moderação na Twitch: modos de chat, castigos, banimentos, VIPs, moderadores, modo escudo e shoutouts.

## Subscriber Only

- Classe: subação
- Código: 12
- Tipo: SubscriberOnly
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga ou desliga o modo só inscritos no chat da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Só inscritos | `status` | Ligado liga o modo, desligado o desliga. |

### Argumentos

Nenhum valor definido.

## Emote Only

- Classe: subação
- Código: 13
- Tipo: EmoteOnly
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga ou desliga o modo só emotes no chat da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Só emotes | `status` | Ligado liga o modo, desligado o desliga. |

### Argumentos

Nenhum valor definido.

## Slow Mode

- Classe: subação
- Código: 14
- Tipo: SlowMode
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga ou desliga o modo lento e define quantos segundos um espectador espera entre mensagens.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Modo lento | `status` | Ligado liga o modo, desligado o desliga. |
| Duração (segundos) | `duration` | A espera entre mensagens, em segundos. |

### Argumentos

Nenhum valor definido.

## Timeout User

- Classe: subação
- Código: 20
- Tipo: TwitchTimeoutUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Dá castigo (timeout) a um usuário no chat da Twitch por alguns segundos. O Streamerz consulta o login primeiro e depois envia o castigo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Duração (segundos) | `duration` | Quanto tempo o castigo dura. Menos que 1 é enviado como 1. |
| Motivo | `reason` | O motivo que a Twitch mostra aos moderadores. |

### Argumentos

- `timeoutResult`: verdadeiro quando a Twitch aceitou o castigo, senão falso.
- `timedOutUser`, `timedOutUserName`: o login como digitado.
- `timedOutUserType`: `twitch`.
- `timedOutUserId`: o ID de usuário da Twitch.

### Observações

- Nada é enviado quando o login não é encontrado, e `timeoutResult` fica falso.

## Get Shield Mode Status

- Classe: subação
- Código: 26
- Tipo: TwitchGetShieldModeStatus
- Categoria: Twitch/Moderation/Shield
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Lê se o modo escudo está ligado no canal.

### Campos

Nenhum.

### Argumentos

- `shieldMode`: verdadeiro quando o modo escudo está ligado, senão falso. Não é definido quando a Twitch não responde.

## Update Shield Mode Status

- Classe: subação
- Código: 27
- Tipo: TwitchUpdateShieldModeStatus
- Categoria: Twitch/Moderation/Shield
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga ou desliga o modo escudo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Modo escudo | `status` | Ligado liga o modo escudo, desligado o desliga. |

### Argumentos

Nenhum valor definido.

## Follow Mode

- Classe: subação
- Código: 28
- Tipo: TwitchFollowMode
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga ou desliga o modo seguidores. Com ele ligado, um espectador precisa seguir o canal por um tempo antes de poder escrever no chat.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Modo seguidores | `status` | Ligado liga o modo, desligado o desliga. |
| Duração (minutos) | `duration` | Há quantos minutos o espectador precisa seguir antes de escrever. |

### Argumentos

Nenhum valor definido.

## Send Shoutout

- Classe: subação
- Código: 29
- Tipo: TwitchSendShoutout
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Dá um shoutout a outro canal no chat da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do canal que recebe o shoutout. |

### Argumentos

- `shoutoutSuccess`: verdadeiro quando a Twitch aceitou o shoutout, senão falso.

## Add VIP

- Classe: subação
- Código: 502
- Tipo: TwitchAddVip
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como dono do canal (o streamer)

Torna um usuário VIP do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Só o dono do canal pode fazer isso. As regras da Twitch recusam o login de um moderador.

## Remove VIP

- Classe: subação
- Código: 503
- Tipo: TwitchRemoveVip
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como dono do canal (o streamer)

Remove o emblema VIP de um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Só o dono do canal pode fazer isso.

## Add Moderator

- Classe: subação
- Código: 504
- Tipo: TwitchAddModerator
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como dono do canal (o streamer)

Torna um usuário moderador do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Só o dono do canal pode fazer isso.

## Remove Moderator

- Classe: subação
- Código: 505
- Tipo: TwitchRemoveModerator
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como dono do canal (o streamer)

Remove o cargo de moderador de um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

Nenhum valor definido.

### Observações

- Só o dono do canal pode fazer isso.

## Ban User

- Classe: subação
- Código: 511
- Tipo: TwitchBanUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Bane um usuário do canal. O Streamerz consulta o login primeiro e depois envia o banimento.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Motivo | `reason` | O motivo do banimento. |

### Argumentos

- `banResult`: verdadeiro quando a Twitch aceitou o banimento, senão falso.
- `bannedUser`, `bannedUserName`: o login como digitado.
- `bannedUserType`: `twitch`.
- `bannedUserId`: o ID de usuário da Twitch.

## Unban User

- Classe: subação
- Código: 512
- Tipo: TwitchUnbanUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Remove o banimento de um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `unbanResult`: verdadeiro quando a Twitch aceitou a mudança, senão falso.
- `unbannedUser`, `unbannedUserName`: o login.
- `unbannedUserType`: `twitch`.
- `unbannedUserId`: o ID de usuário da Twitch.

### Observações

- Um `@` no começo do login é removido.

## UnTimeout User

- Classe: subação
- Código: 513
- Tipo: TwitchUnTimeoutUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Encerra antes da hora o castigo de um usuário no chat.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

- `unTimedOutResult`: verdadeiro quando a Twitch aceitou a mudança, senão falso.
- `unTimedOutUser`, `unTimedOutUserName`: o login.
- `unTimedOutUserType`: `twitch`.
- `unTimedOutUserId`: o ID de usuário da Twitch.

### Observações

- Um `@` no começo do login é removido.

## Warn User

- Classe: subação
- Código: 565
- Tipo: TwitchWarnUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Envia um aviso a um usuário, com um motivo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Motivo | `reason` | O motivo do aviso. |

### Argumentos

- `warnedResult`: verdadeiro quando a Twitch aceitou o aviso, senão falso.
- `warnedUser`, `warnedUserName`: o login como digitado.
- `warnedUserType`: `twitch`.
- `warnedUserId`: o ID de usuário da Twitch.

## Add Suspicious Status

- Classe: subação
- Código: 579
- Tipo: TwitchAddSuspiciousStatus
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Marca um usuário como suspeito, para a Twitch tratar as mensagens dele com cuidado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |
| Situação | `status` | Monitorado (0): as mensagens aparecem, marcadas para os moderadores. Restrito (1): as mensagens esperam a aprovação de um moderador. |

### Argumentos

Nenhum valor definido.

## Remove Suspicious Status

- Classe: subação
- Código: 580
- Tipo: TwitchRemoveSuspiciousStatus
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Remove a marca de suspeito de um usuário.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | O login do usuário. |

### Argumentos

Nenhum valor definido.

## Purge User

- Classe: subação
- Código: 99501
- Tipo: TwitchPurgeUser
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Tira do chat da Twitch as mensagens de alguém, com um castigo de um segundo. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |
| Motivo | `reason` | Por quê, para os moderadores. Opcional. |

### Argumentos

- `purgeResult`: verdadeiro quando deu certo.
- `purgedUserName`, `purgedUserId`: quem foi.

## Block User

- Classe: subação
- Código: 99534
- Tipo: TwitchBlockUser
- Categoria: Twitch/Moderation
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Bloqueia alguém na Twitch, como streamer. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Unblock User

- Classe: subação
- Código: 99535
- Tipo: TwitchUnblockUser
- Categoria: Twitch/Moderation
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Desbloqueia alguém na Twitch. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Chat Mode for a While

- Classe: subação
- Código: 99544
- Tipo: TwitchChatModeFor
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal (o streamer, ou um moderador de lá)

Liga um modo de chat e o volta ao que era depois de um tempo: modo lento, só seguidores, só inscritos, só emotes ou chat único. Esta subação é só do Streamerz: o Streamer.bot não a tem e a pula em uma exportação.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| mode | `mode` | Qual modo. |
| Segundos (lento) ou minutos (seguidores), vazio: 30 ou qualquer seguidor | `value` | Modo lento: os segundos entre mensagens (vazio: 30). Só seguidores: há quantos minutos precisam seguir (vazio: qualquer seguidor). |
| Duração | `duration` | Por quanto tempo fica ligado. Precisa de um tempo, senão nunca acabaria. |

### Argumentos

Nenhum valor definido.

### Observações

- O chat volta ao que era quando isto começou: um modo que já estava ligado continua ligado, com o valor antigo.
- Se o Streamerz fechar antes, o chat não é restaurado: desligue o modo à mão.

## Delete Message

- Classe: subação
- Código: 581
- Tipo: TwitchDeleteMessage
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como moderador do canal

Apaga uma única mensagem de chat na Twitch pelo ID.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `messageId` | O UUID da mensagem de chat a apagar. |

### Argumentos

- `deleteMessageResult`: verdadeiro quando a Twitch apagou a mensagem, senão falso.

## Resolve AutoMod Message

- Classe: subação
- Código: 582
- Tipo: TwitchResolveAutoModMessage
- Categoria: Twitch/Moderation/AutoMod
- Requisitos: um login na Twitch como moderador do canal

Aprova ou recusa uma mensagem segurada pelo AutoMod da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `messageId` | O ID da mensagem segurada pelo AutoMod. |
| Ação | `action` | Permitir (0) ou Recusar (1). |

### Argumentos

- `resolveAutoModResult`: verdadeiro quando a Twitch aceitou a decisão, senão falso.

## Add Blocked Term

- Classe: subação
- Código: 583
- Tipo: TwitchAddBlockedTerm
- Categoria: Twitch/Moderation/Terms
- Requisitos: um login na Twitch como moderador do canal

Adiciona uma palavra ou frase à lista de termos bloqueados do AutoMod do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Termo | `text` | A palavra ou frase a bloquear. |

### Argumentos

- `blockedTermResult`: verdadeiro quando foi adicionada, senão falso.
- `blockedTermId`: o ID do termo criado.
- `blockedTermText`: o texto do termo bloqueado.

## Remove Blocked Term

- Classe: subação
- Código: 584
- Tipo: TwitchRemoveBlockedTerm
- Categoria: Twitch/Moderation/Terms
- Requisitos: um login na Twitch como moderador do canal

Remove do canal um termo bloqueado pelo ID do termo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do termo | `termId` | O ID do termo bloqueado a remover. |

### Argumentos

- `removeBlockedTermResult`: verdadeiro quando foi removido, senão falso.

## Get Blocked Terms

- Classe: subação
- Código: 585
- Tipo: TwitchGetBlockedTerms
- Categoria: Twitch/Moderation/Terms
- Requisitos: um login na Twitch como moderador do canal

Lê até 100 termos bloqueados configurados no canal.

### Campos

Nenhum.

### Argumentos

- `blockedTermCount`: quantos termos bloqueados vieram.
- `blockedTerm0.id`, `blockedTerm0.text` e assim por diante: cada termo bloqueado.
- `blockedTerms`: lista JSON dos termos bloqueados.

## Resolve Unban Request

- Classe: subação
- Código: 586
- Tipo: TwitchResolveUnbanRequest
- Categoria: Twitch/Moderation/Unban Requests
- Requisitos: um login na Twitch como moderador do canal

Aprova ou recusa um pedido de desbanimento da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do pedido de desbanimento | `unbanRequestId` | O ID do pedido de desbanimento. |
| Decisão | `status` | Aprovar (0) ou Recusar (1). |
| Resposta | `resolutionText` | Nota opcional enviada com a decisão. |

### Argumentos

- `resolveUnbanRequestResult`: verdadeiro quando a Twitch aceitou a decisão, senão falso.
- `unbanRequestStatus`: o status resultante (`approved` ou `denied`).

## Get Unban Requests

- Classe: subação
- Código: 587
- Tipo: TwitchGetUnbanRequests
- Categoria: Twitch/Moderation/Unban Requests
- Requisitos: um login na Twitch como moderador do canal

Lista os pedidos de desbanimento da Twitch filtrados por status.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Situação | `status` | Pendente (0), Aprovado (1), Recusado (2), Reconhecido (3) ou Cancelado (4). |

### Argumentos

- `unbanRequestCount`: quantos pedidos vieram.
- `unbanRequest0.id`, `unbanRequest0.userId`, `unbanRequest0.userLogin`, `unbanRequest0.userName`, `unbanRequest0.status`, `unbanRequest0.text` e assim por diante.
- `unbanRequests`: lista JSON dos pedidos de desbanimento.

## Unique Chat Mode

- Classe: subação
- Código: 588
- Tipo: TwitchUniqueChatMode
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal

Liga ou desliga o modo de chat único (antigo R9K) no chat da Twitch.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ativo | `status` | Ligado liga o modo de chat único, desligado o desliga. |

### Argumentos

- `uniqueModeEnabled`: booleano com o estado resultante do modo de chat único.

## Chat Delay

- Classe: subação
- Código: 589
- Tipo: TwitchChatDelay
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal

Liga ou desliga o atraso de chat para quem não é moderador e define a duração (2, 4 ou 6 segundos).

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Ativo | `status` | Ligado liga o atraso do chat, desligado o desliga. |
| Atraso | `duration` | Atraso em segundos (a Twitch aceita 2, 4 ou 6). |

### Argumentos

- `chatDelayEnabled`: booleano que diz se o atraso do chat está ligado.
- `chatDelayDuration`: a duração do atraso em segundos, quando ligado.

## Get Chat Settings

- Classe: subação
- Código: 590
- Tipo: TwitchGetChatSettings
- Categoria: Twitch/Moderation/Chat Modes
- Requisitos: um login na Twitch como moderador do canal

Lê as configurações de chat atuais do canal na Twitch.

### Campos

Nenhum.

### Argumentos

- `emoteMode`, `followerMode`, `followerModeDuration`, `slowMode`, `slowModeWaitTime`, `subscriberMode`, `uniqueChatMode`, `nonModeratorChatDelay`, `nonModeratorChatDelayDuration`.

## Get AutoMod Settings

- Classe: subação
- Código: 591
- Tipo: TwitchGetAutoModSettings
- Categoria: Twitch/Moderation/AutoMod
- Requisitos: um login na Twitch como moderador do canal

Lê os níveis de filtragem atuais do AutoMod do canal na Twitch.

### Campos

Nenhum.

### Argumentos

- `automod.overallLevel`, `automod.aggression`, `automod.bullying`, `automod.disability`, `automod.misogyny`, `automod.raceEthnicityOrReligion`, `automod.sexBasedTerms`, `automod.sexualitySexOrGender`, `automod.swearing`.

## Update AutoMod Settings

- Classe: subação
- Código: 592
- Tipo: TwitchUpdateAutoModSettings
- Categoria: Twitch/Moderation/AutoMod
- Requisitos: um login na Twitch como moderador do canal

Atualiza o nível de uma ou mais categorias do AutoMod da Twitch (de 0 a 4). Um campo fora de 0 a 4 (como `-1` ou vazio) mantém o valor atual do canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Agressão | `aggression` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Bullying | `bullying` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Deficiência | `disability` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Misoginia | `misogyny` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Raça/Etnia/Religião | `raceEthnicityOrReligion` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Termos sexuais | `sexBasedTerms` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Sexualidade/Sexo/Gênero | `sexualitySexOrGender` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |
| Palavrões | `swearing` | Nível de filtragem de 0 a 4 (ou -1/vazio para manter o atual). |

### Argumentos

- `updateAutoModSettingsResult`: verdadeiro quando a Twitch atualizou as configurações, senão falso.
- `automod.overallLevel`, `automod.aggression`, `automod.bullying`, `automod.disability`, `automod.misogyny`, `automod.raceEthnicityOrReligion`, `automod.sexBasedTerms`, `automod.sexualitySexOrGender`, `automod.swearing`.

## Check AutoMod Status

- Classe: subação
- Código: 593
- Tipo: TwitchCheckAutoModStatus
- Categoria: Twitch/Moderation/AutoMod
- Requisitos: um login na Twitch como streamer

Testa se o AutoMod da Twitch deixaria passar uma mensagem no canal.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID da mensagem | `msgId` | ID opcional da verificação (gerado automaticamente se vazio). |
| Mensagem | `message` | Texto a verificar no AutoMod. |

### Argumentos

- `autoModStatusResult`: verdadeiro quando a verificação deu certo, senão falso.
- `isPermitted`: verdadeiro se o AutoMod deixaria a mensagem passar, falso se a seguraria.

## Get Banned Users

- Classe: subação
- Código: 594
- Tipo: TwitchGetBannedUsers
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como streamer

Lê os usuários banidos e em castigo do canal, com filtro opcional por login.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Login do usuário | `userLogin` | Login opcional para filtrar; deixe vazio para listar até 100 usuários banidos. |

### Argumentos

- `bannedUserCount`: quantos usuários banidos vieram.
- `bannedUser0.userId`, `bannedUser0.userLogin`, `bannedUser0.userName`, `bannedUser0.expiresAt`, `bannedUser0.reason`, `bannedUser0.moderatorName` e assim por diante.
- `bannedUsers`: lista JSON dos banimentos.

## Get Moderators

- Classe: subação
- Código: 595
- Tipo: TwitchGetModerators
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como streamer

Lê até 100 moderadores do canal.

### Campos

Nenhum.

### Argumentos

- `moderatorCount`: quantos moderadores vieram.
- `moderator0.userId`, `moderator0.userLogin`, `moderator0.userName` e assim por diante.
- `moderators`: lista JSON dos moderadores.

## Get VIPs

- Classe: subação
- Código: 596
- Tipo: TwitchGetVips
- Categoria: Twitch/Moderation
- Requisitos: um login na Twitch como streamer

Lê até 100 VIPs do canal.

### Campos

Nenhum.

### Argumentos

- `vipCount`: quantos VIPs vieram.
- `vip0.userId`, `vip0.userLogin`, `vip0.userName` e assim por diante.
- `vips`: lista JSON dos VIPs.
