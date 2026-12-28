# Integrations / Spotify / Playlists (subações)

## Get my playlists

- Classe: subação
- Código: 99860
- Tipo: SpotifyGetPlaylists
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Lê as primeiras 50 playlists do streamer. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa a conta do Spotify conectada.

### Argumentos

- `spotifyResult`: objeto com até 50 playlists.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Create playlist

- Classe: subação
- Código: 99861
- Tipo: SpotifyCreatePlaylist
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Cria uma playlist privada com nome e descrição. Dispara Playlist changed. O resultado tem o ID e o link dela. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome | `value` | Nome da playlist, obrigatório. As variáveis são expandidas. |
| Descrição | `extra` | Descrição da playlist, opcional. A playlist é criada privada. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: objeto da playlist criada, com o ID e o link.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Defina Nome como `Songs from chat` e Descrição como `Viewer requests`.

## Add current song to playlist

- Classe: subação
- Código: 99862
- Tipo: SpotifyAddCurrentToPlaylist
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Adiciona a música que está tocando a uma playlist (link, URI ou ID). Dispara Playlist changed. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Playlist | `value` | Link completo, URI ou ID de uma playlist do Spotify. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Add song to playlist

- Classe: subação
- Código: 99863
- Tipo: SpotifyAddSongToPlaylist
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Adiciona a uma playlist uma música encontrada por link ou palavras. Dispara Playlist changed. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Playlist | `value` | Link completo, URI ou ID de uma playlist do Spotify. As variáveis são expandidas. |
| Música | `extra` | Link completo ou URI de uma música do Spotify, ou palavras para buscar. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Escolha o link da playlist e defina Música como `%rawInput%`.

## Remove current song from playlist

- Classe: subação
- Código: 99864
- Tipo: SpotifyRemoveCurrentFromPlaylist
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Tira de uma playlist a música que está tocando. Dispara Playlist changed. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Playlist | `value` | Link completo, URI ou ID de uma playlist do Spotify. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Get playlist songs

- Classe: subação
- Código: 99865
- Tipo: SpotifyGetPlaylistTracks
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Lê as primeiras 50 músicas de uma playlist. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Playlist | `value` | Link completo, URI ou ID de uma playlist do Spotify. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: objeto com até 50 itens da playlist.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

## Rename playlist

- Classe: subação
- Código: 99866
- Tipo: SpotifyRenamePlaylist
- Categoria: Integrations/Spotify/Playlists
- Requisitos: Login na API do Spotify

Dá um novo nome a uma playlist. Dispara Playlist changed. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Playlist | `value` | Link completo, URI ou ID de uma playlist do Spotify. As variáveis são expandidas. |
| Novo nome | `extra` | Novo nome da playlist, obrigatório. As variáveis são expandidas. |

### Argumentos

- `spotifyResult`: nulo em caso de sucesso, quando o Spotify não devolve corpo de resposta.
- `spotifyText`: até dez nomes legíveis em uma linha, quando o resultado tem nomes.
- `spotifyCount`: número de itens do resultado, que pode passar os nomes mostrados no resumo.
- `spotifyError`: vazio em caso de sucesso, ou um motivo de falha legível. Na falha, o resultado é nulo, o texto é vazio e a contagem é zero.

Ler o estado não inicia uma consulta em segundo plano. Se o Spotify exige permissões acrescentadas depois do seu login, reconecte a conta em Integrações.

### Exemplo

Escolha uma playlist e digite o novo nome.
