# Twitch / Schedule (subações)

Lê e muda a programação de lives do canal.

## Get Schedule

- Classe: subação
- Código: 99536
- Tipo: TwitchGetSchedule
- Categoria: Twitch/Schedule
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Lê a programação de lives do canal. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

- `segmentCount`: quantos horários foram encontrados.
- `segment0Id`, `segment0Start`, `segment0End`, `segment0Title`, `segment0Category`, `segment0Recurring` e assim por diante para cada um (`segment1Id`...).
- `onVacation`: verdadeiro enquanto a programação está de férias.

## Add Schedule Segment

- Classe: subação
- Código: 99537
- Tipo: TwitchAddScheduleSegment
- Categoria: Twitch/Schedule
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Adiciona uma live à programação do canal. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Começa (2026-12-01 20:00) | `start` | Quando começa: `2026-12-01 20:00` no horário deste computador, ou ISO 8601 com o fuso. |
| Duração | `duration` | Quanto dura (de 30 minutos a 23 horas). |
| Título | `title` | O título da live. Opcional. |
| Categoria | `category` | A categoria, pelo nome. Opcional. |
| Toda semana | `recurring` | Ligado: toda semana nesse horário. |

### Argumentos

- `segmentId`: o novo horário.

## Cancel Next Schedule Segment

- Classe: subação
- Código: 99538
- Tipo: TwitchCancelScheduleSegment
- Categoria: Twitch/Schedule
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Cancela a próxima live da programação. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

Nenhum.

### Argumentos

- `segmentId`: o horário cancelado.

## Set Vacation

- Classe: subação
- Código: 99539
- Tipo: TwitchSetVacation
- Categoria: Twitch/Schedule
- Requisitos: o login do streamer na Twitch com mais permissões (Contas, Twitch, Permitir mais)

Coloca a programação de férias entre duas datas, ou encerra as férias. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Giro | `state` | Ligado ou Desligado. |
| Começa (2026-12-01 20:00) | `start` | De: `2026-12-20 00:00` no horário deste computador. |
| Até (2027-01-05 00:00) | `end` | Até: `2027-01-05 00:00` no horário deste computador. |

### Argumentos

Nenhum valor definido.
