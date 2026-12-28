# Integrations / Pear Desktop (subações)

O Pear Desktop toca o YouTube Music. O Streamerz conversa com o plugin API Server dele, que precisa estar ligado, e com o endereço para o qual foi aprovado. Uma etapa que falha também dispara Pear Desktop Error.

## Pedido de música

- Classe: subação
- Código: 99910
- Tipo: PearSongRequest
- Categoria: Integrations/Pear Desktop
- Requisitos: Pear Desktop conectado

Recebe pedidos de música do chat para a fila do Pear Desktop, com as mesmas regras do do Spotify. O modelo de pedidos de música do Pear Desktop o configura com um grupo cujas configurações alimentam todos os campos. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Operação | `operation` | `request` (o padrão), `remove`, `current`, `next`, `queue`, `pos`, `skip`, `voteskip`, `play`, `pause`, `volume`, `bansong` ou `like`. |
| Música | `query` | Um link do YouTube Music ou do YouTube, um ID de vídeo ou palavras para buscar. Playlists, canais e álbuns são recusados. Para `remove`, um `@name` ou número de um moderador; para `volume`, 0 a 100. |
| Inserir | `insert` | `end` coloca um pedido no fim da fila; qualquer outra coisa o coloca depois dos pedidos já em espera. |
| Quem | `who` | O cargo mínimo: `everyone`, `subscribers`, `vips`, `moderators` ou `broadcaster`. |
| Pedidos abertos | `open` | `false` fecha os pedidos: um pedido é recusado com `msgClosed`. Vazio: abertos. |
| Responder | `reply`, `replyDone` | O que `pearReply` diz quando deu certo (e quando uma votação ou um volume terminou). |
| Limites | `maxPerUser`, `maxPerSubscriber`, `unlimitedWho`, `maxLengthMs` | Músicas por espectador (0 é sem limite), para inscritos, os cargos sem limite, a música mais longa. |
| Blocos | `blockExplicit`, `explicitWho`, `blockedUsers`, `blockedArtists`, `blockedSongs` | Músicas explícitas e quem ainda pode pedir, depois listas separadas por vírgulas. |
| Pular | `skipOwn`, `skipCooldownMs`, `votesNeeded` | Um espectador pula a própria música, a espera entre pulos, os votos. |
| Respostas a falhas | `msgNotAllowed`, `msgNoQuery`, `msgNotFound`, `msgUnsupported`, `msgBlockedArtist`, `msgBlockedSong`, `msgExplicit`, `msgUnavailable`, `msgTooLong`, `msgDuplicate`, `msgMaxRequests`, `msgSkipCooldown`, `msgClosed`, `msgError`, `msgEmpty`, `msgNoPos`, `msgNoRemove`, `msgNoVolume` | O que `pearReply` diz em cada caso; vazio usa o texto simples. |

### Argumentos

- `pearQueued` e `pearOk`: `true` ou `false`, como texto.
- `pearReply`: o que dizer; vazio quando nada deve ser dito (um espectador bloqueado).
- `pearError`: por que falhou, em palavras para o espectador.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: a música.
- `pearRequester`, `pearRequestedBy`: quem pediu.
- `pearPosition`, `pearTimeToPlay`: onde o pedido está na fila (1 é o próximo) e quando toca.
- `pearList`: para `queue` e `pos`, "#1 Artist - Title (@user) | #2 ...".
- `pearVotes`, `pearVolume`, `pearMaxLength`, `pearMaxRequests`, `pearPlaying`.

Cada campo pode ser uma variável como `%group.maxPerUser%`. Os pedidos disparam Song Requested, Song Request Refused, Song Request Taken Back, Song Skipped, Vote Skip, Song Blocked e Song Liked.
