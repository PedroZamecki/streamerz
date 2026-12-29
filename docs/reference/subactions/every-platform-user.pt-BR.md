# Every Platform / User (subações)

Procura pessoas em cada plataforma escolhida, ou na de onde veio o gatilho.

## Get User Info for Target

- Classe: subação
- Código: 99733
- Tipo: AllGetUserInfoForTarget
- Categoria: Every Platform/User
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Entrega os valores do alvo (`targetUser`...) de alguém, em cada plataforma escolhida. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

- Os do Get User Info for Target de cada plataforma (`targetUser`, `targetUserId`...).
