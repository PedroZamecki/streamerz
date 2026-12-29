# Streamerz / Spotify (subações)

## Pedido de música do Spotify

- Classe: subação
- Código: 99802
- Tipo: StreamerzSpotifyQueue
- Categoria: Integrations/Spotify
- Requisitos: uma conta do Spotify conectada

Adiciona uma música à fila do Spotify. Esta subação própria do Streamerz não existe no
Streamer.bot. Em uma instância de desenvolvimento, o Spotify precisa ser conectado explicitamente.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Operação | `operation` | `request` (o padrão), `remove`, `current`, `next`, `queue`, `pos`, `skip`, `voteskip`, `play`, `pause`, `volume`, `bansong` ou `like`. |
| Música | `query` | Um link de música, um URI do Spotify ou uma busca. Para `remove`, um `@name` ou número de um moderador; para `volume`, 0 a 100. |
| Quem | `who` | O cargo mínimo: `everyone`, `subscribers`, `vips`, `moderators` ou `broadcaster`. |
| Pedidos abertos | `open` | `false` fecha os pedidos: um pedido é recusado com `msgClosed`. Vazio: abertos. |
| Responder | `reply`, `replyDone` | O que `spotifyReply` diz quando deu certo (e quando uma votação ou um volume terminou). |
| Limites | `maxPerUser`, `maxPerSubscriber`, `unlimitedWho`, `maxLengthMs` | Músicas por espectador (0 é sem limite), para inscritos, os cargos sem limite, a música mais longa. |
| Blocos | `blockExplicit`, `explicitWho`, `blockedUsers`, `blockedArtists`, `blockedSongs` | Músicas explícitas e quem ainda pode pedir, depois listas separadas por vírgulas. |
| Pular | `skipOwn`, `skipCooldownMs`, `votesNeeded` | Um espectador pula a própria música, a espera entre pulos, os votos. |
| Respostas a falhas | `msgNotAllowed`, `msgNoQuery`, `msgNotFound`, `msgUnsupported`, `msgBlockedArtist`, `msgBlockedSong`, `msgExplicit`, `msgUnavailable`, `msgTooLong`, `msgDuplicate`, `msgMaxRequests`, `msgSkipCooldown`, `msgError`, `msgEmpty`, `msgNoPos`, `msgNoRemove`, `msgNoVolume`, `msgClosed` | O que `spotifyReply` diz em cada caso; vazio usa o texto simples. |

Cada campo pode ser uma variável como `%group.maxPerUser%`, então as configurações de um grupo o alimentam. Um pedido é
entregue à fila do Spotify na hora (no dispositivo ativo, ou no último que o Spotify usou).

### Argumentos

- `spotifyQueued`: `true` ou `false`, como texto, para um If compará-lo com `true`.
- `spotifyReply`: o que dizer; vazio quando nada deve ser dito (um espectador bloqueado).
- `spotifyError`: por que falhou, em palavras para o espectador.
- `spotifyTitle`, `spotifyArtist`, `spotifyUri`, `spotifyRequester`, `spotifyRequestedBy`: a música.
- `spotifyPosition`, `spotifyTimeToPlay`: onde o pedido está na fila (1 é o próximo) e quando toca.
- `spotifyList`: para `queue` e `pos`, "#1 Artist - Title (@user) | #2 ...".
- `spotifyVotes`, `spotifyVolume`, `spotifyMaxLength`, `spotifyMaxRequests`, `spotifyPlaying`.
