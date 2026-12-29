# Every Platform / Moderation (subações)

Moderação que age em cada plataforma escolhida, ou na de onde veio o gatilho.

## Remove Timeout

- Classe: subação
- Código: 99726
- Tipo: AllRemoveTimeout
- Categoria: Every Platform/Moderation
- Requisitos: os logins das plataformas em que age (cada uma é pulada, com uma linha no registro, quando não pode)

Encerra o castigo (timeout) de alguém em cada plataforma escolhida (Twitch, Kick, e YouTube quando foi o Streamerz que o aplicou). Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Plataformas | `platforms` | As plataformas em que agir, marcadas. Nenhuma marcada: a plataforma de onde veio o gatilho. |
| Quem | `userLogin` | Quem: a pessoa que iniciou a ação (`%userName%`, o padrão), o nome digitado depois de um comando (`%input0%`) ou qualquer nome digitado. As variáveis são preenchidas primeiro. |

### Argumentos

- Os do UnTimeout User de cada plataforma.
